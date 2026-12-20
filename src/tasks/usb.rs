use alloc::vec;
use core::sync::atomic::Ordering;
use embassy_futures::{
    join::join3,
    select::{select, Either},
};
use embassy_rp::{peripherals::USB, usb::Driver};
use embassy_time::{with_timeout, Duration};
use embassy_usb::{
    class::cdc_acm::{CdcAcmClass, ControlChanged, Receiver, Sender, State},
    driver::Driver as UsbDriver,
    Builder, Config,
};
use embedded_io_async::Write;
use pico_ledger_core::{
    psbt::MAX_PSBT_BYTES,
    signals::{Message, SignerMessage},
    transport::{Header, Kind, HEADER_LEN},
};
use static_cell::StaticCell;

use crate::signals::{UsbResponse, DISPLAY_READY, MESSAGE_QUEUE, SIGNER_CHANNEL, USB_RESPONSE};

const MAX_PACKET_SIZE: u16 = 64;
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

struct UsbResources {
    logger_state: State<'static>,
    protocol_state: State<'static>,
    config_descriptor: [u8; 256],
    bos_descriptor: [u8; 32],
    msos_descriptor: [u8; 16],
    control_buf: [u8; 64],
}

impl UsbResources {
    const fn new() -> Self {
        Self {
            logger_state: State::new(),
            protocol_state: State::new(),
            config_descriptor: [0; 256],
            bos_descriptor: [0; 32],
            msos_descriptor: [0; 16],
            control_buf: [0; 64],
        }
    }
}

static USB_RESOURCES: StaticCell<UsbResources> = StaticCell::new();

/// Runs a composite USB device with one logging port and one PSBT protocol port.
#[embassy_executor::task]
pub async fn usb_task(driver: Driver<'static, USB>) {
    let resources = USB_RESOURCES.init(UsbResources::new());
    let mut config = Config::new(0xc0de, 0xcafe);
    config.manufacturer = Some("pico-ledger");
    config.product = Some("pico-ledger");
    config.serial_number = Some("PICOLEDGER1");

    let mut builder = Builder::new(
        driver,
        config,
        &mut resources.config_descriptor,
        &mut resources.bos_descriptor,
        &mut resources.msos_descriptor,
        &mut resources.control_buf,
    );
    let logger_class = CdcAcmClass::new(&mut builder, &mut resources.logger_state, MAX_PACKET_SIZE);
    let protocol_class =
        CdcAcmClass::new(&mut builder, &mut resources.protocol_state, MAX_PACKET_SIZE);
    let mut device = builder.build();

    let logger = embassy_usb_logger::with_class!(1024, log::LevelFilter::Info, logger_class);
    let protocol = protocol_loop(protocol_class);
    join3(device.run(), logger, protocol).await;
}

async fn protocol_loop<'d, D: UsbDriver<'d>>(class: CdcAcmClass<'d, D>) -> ! {
    let (mut sender, mut receiver, control) = class.split_with_control();
    let mut next_id = 0u32;

    loop {
        wait_for_session(&mut receiver, &control).await;
        let mut active = None;
        select(
            wait_dtr(&control, false),
            protocol_session(&mut sender, &mut receiver, &mut next_id, &mut active),
        )
        .await;

        if let Some(request_id) = active {
            // Complete cancellation before a new session can submit a request.
            SIGNER_CHANNEL
                .send(SignerMessage::CancelUsb { request_id })
                .await;
            while !matches!(USB_RESPONSE.wait().await, UsbResponse::Cancelled) {}
        }
        wait_dtr(&control, false).await;
    }
}

async fn wait_for_session<'d, D: UsbDriver<'d>>(
    receiver: &mut Receiver<'d, D>,
    control: &ControlChanged<'d>,
) {
    let mut discard = [0; MAX_PACKET_SIZE as usize];
    loop {
        receiver.wait_connection().await;
        if matches!(
            select(wait_dtr(control, true), receiver.read_packet(&mut discard)).await,
            Either::First(())
        ) {
            return;
        }
    }
}

async fn wait_dtr(control: &ControlChanged<'_>, open: bool) {
    while control.dtr() != open {
        control.control_changed().await;
    }
}

async fn protocol_session<'d, D: UsbDriver<'d>>(
    sender: &mut Sender<'d, D>,
    receiver: &mut Receiver<'d, D>,
    next_id: &mut u32,
    active: &mut Option<u32>,
) -> Result<(), ()> {
    let mut packet = [0; MAX_PACKET_SIZE as usize];
    loop {
        let mut encoded = [0; HEADER_LEN];
        // An open, idle port may stay idle. Once bytes arrive, bound the rest.
        let first = read_data_packet(receiver, &mut packet).await?;
        let start = encoded.get_mut(..first).ok_or(())?;
        start.copy_from_slice(packet.get(..first).ok_or(())?);
        receive_frame(receiver, &mut packet, encoded.get_mut(first..).ok_or(())?).await?;
        let header = match Header::decode(&encoded) {
            Ok(header) => header,
            Err(error) => {
                let wire_id = u16::from_le_bytes([encoded[6], encoded[7]]);
                send_frame(sender, wire_id, Kind::Error, error.as_bytes()).await?;
                continue;
            }
        };
        let wire_id = header.request_id;
        let id = *next_id;
        let (command, response_kind) = match header.kind {
            Kind::Ping if header.payload_len == 0 => {
                send_frame(sender, wire_id, Kind::Pong, &[]).await?;
                continue;
            }
            Kind::SignPsbt => {
                let len = usize::try_from(header.payload_len).map_err(|_| ())?;
                if len == 0 || len > MAX_PSBT_BYTES {
                    send_frame(sender, wire_id, Kind::Error, b"Invalid PSBT length").await?;
                    continue;
                }
                if !DISPLAY_READY.load(Ordering::Acquire) {
                    send_frame(sender, wire_id, Kind::Error, b"Display unavailable").await?;
                    continue;
                }
                send_frame(sender, wire_id, Kind::Ready, &[]).await?;
                let mut bytes = vec![0; len];
                receive_frame(receiver, &mut packet, &mut bytes).await?;
                (
                    SignerMessage::ReviewPsbt {
                        request_id: id,
                        bytes,
                    },
                    Kind::SignedPsbt,
                )
            }
            Kind::ExportDescriptor if header.payload_len == 0 => {
                if !DISPLAY_READY.load(Ordering::Acquire) {
                    send_frame(sender, wire_id, Kind::Error, b"Display unavailable").await?;
                    continue;
                }
                (
                    SignerMessage::ExportDescriptor { request_id: id },
                    Kind::Descriptor,
                )
            }
            _ => {
                send_frame(sender, wire_id, Kind::Error, b"Unsupported request").await?;
                continue;
            }
        };

        // Wire IDs can repeat across host processes. UI approvals use a separate ID.
        *next_id = next_id.wrapping_add(1);
        *active = Some(id);
        SIGNER_CHANNEL.send(command).await;
        let UsbResponse::Completed { request_id, result } =
            with_timeout(REQUEST_TIMEOUT, USB_RESPONSE.wait())
                .await
                .map_err(|_| ())?
        else {
            return Err(());
        };
        if request_id != id {
            return Err(());
        }
        finish_request(sender, header, id, response_kind, result).await?;
        *active = None;
    }
}

async fn finish_request<'d, D: UsbDriver<'d>>(
    sender: &mut Sender<'d, D>,
    header: Header,
    id: u32,
    response_kind: Kind,
    result: Result<alloc::vec::Vec<u8>, &'static str>,
) -> Result<(), ()> {
    let event = match result {
        Ok(bytes) => {
            send_frame(sender, header.request_id, response_kind, &bytes).await?;
            match response_kind {
                Kind::SignedPsbt => Message::PsbtSigned { request_id: id },
                _ => Message::DescriptorFinished {
                    request_id: id,
                    status: "Descriptor exported",
                },
            }
        }
        Err(error) => {
            send_frame(sender, header.request_id, Kind::Error, error.as_bytes()).await?;
            match response_kind {
                Kind::SignedPsbt => Message::PsbtFailed {
                    request_id: id,
                    error,
                },
                _ => Message::DescriptorFinished {
                    request_id: id,
                    status: error,
                },
            }
        }
    };
    MESSAGE_QUEUE.send(event).await;
    Ok(())
}

async fn read_data_packet<'d, D: UsbDriver<'d>>(
    receiver: &mut Receiver<'d, D>,
    packet: &mut [u8; MAX_PACKET_SIZE as usize],
) -> Result<usize, ()> {
    loop {
        let n = receiver.read_packet(packet).await.map_err(|_| ())?;
        if n != 0 {
            return Ok(n);
        }
    }
}

async fn receive_frame<'d, D: UsbDriver<'d>>(
    receiver: &mut Receiver<'d, D>,
    packet: &mut [u8; MAX_PACKET_SIZE as usize],
    mut remaining: &mut [u8],
) -> Result<(), ()> {
    with_timeout(TRANSFER_TIMEOUT, async {
        while !remaining.is_empty() {
            let count = read_data_packet(receiver, packet).await?;
            let (dst, rest) = remaining.split_at_mut_checked(count).ok_or(())?;
            dst.copy_from_slice(packet.get(..count).ok_or(())?);
            remaining = rest;
        }
        Ok(())
    })
    .await
    .map_err(|_| ())?
}

async fn send_frame<'d, D: UsbDriver<'d>>(
    sender: &mut Sender<'d, D>,
    request_id: u16,
    kind: Kind,
    payload: &[u8],
) -> Result<(), ()> {
    with_timeout(
        TRANSFER_TIMEOUT,
        write_response(sender, request_id, kind, payload),
    )
    .await
    .map_err(|_| ())?
    .map_err(|_| ())
}

async fn write_response<'d, D>(
    sender: &mut embassy_usb::class::cdc_acm::Sender<'d, D>,
    request_id: u16,
    kind: Kind,
    payload: &[u8],
) -> Result<(), embassy_usb::class::cdc_acm::CdcAcmError>
where
    D: UsbDriver<'d>,
{
    let payload_len = payload.len() as u32;
    sender
        .write_all(
            &Header {
                kind,
                request_id,
                payload_len,
            }
            .encode(),
        )
        .await?;
    sender.write_all(payload).await?;
    if !payload.is_empty() && payload.len().is_multiple_of(usize::from(MAX_PACKET_SIZE)) {
        sender
            .write_packet(&[])
            .await
            .map_err(|_| embassy_usb::class::cdc_acm::CdcAcmError::NotConnected)?;
    }
    Ok(())
}
