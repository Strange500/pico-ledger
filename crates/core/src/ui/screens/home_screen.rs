use alloc::{
    format,
    string::{String, ToString},
};

use crate::{
    signals::{Effects, Message, SignerMessage},
    ui::{
        screen::{Line, Screen},
        state::AppModel,
    },
};

use super::psbt_review::{unavailable_screen, PsbtReview};

enum Phase {
    Idle(&'static str),
    ModeSelection(bitcoin::Network),
    ReceivePending(u32),
    ReceiveAddress {
        index: u32,
        address: String,
    },
    Reviewing {
        request_id: u32,
        review: Option<PsbtReview>,
    },
    Signing(u32),
    Signed,
    DescriptorConfirmation(u32),
    Exporting(u32),
}

const LAST_RECEIVE_INDEX: u32 = (1 << 31) - 1;

pub struct HomeScreen {
    phase: Phase,
    network: bitcoin::Network,
}

fn write_address_rows(rows: &mut [String], address: &str) {
    for (row, chunk) in rows.iter_mut().zip(address.as_bytes().chunks(20)) {
        *row = core::str::from_utf8(chunk).unwrap_or("INVALID").into();
    }
}

fn receive_rows(network: bitcoin::Network, index: u32, address: &str) -> [String; 6] {
    let mut rows = [
        "Receive".into(),
        format!("{} #{index}", network_name(network)),
        String::new(),
        String::new(),
        String::new(),
        "L/R:Index Both:Done".into(),
    ];
    write_address_rows(&mut rows[2..5], address);
    rows
}

fn network_name(network: bitcoin::Network) -> &'static str {
    if network == bitcoin::Network::Regtest {
        "Regtest"
    } else {
        "Testnet"
    }
}

fn display_address(address: &str, network: bitcoin::Network) -> Option<String> {
    use core::str::FromStr;
    let parsed = bitcoin::Address::from_str(address)
        .ok()?
        .require_network(bitcoin::Network::Testnet)
        .ok()?;
    let script = parsed.script_pubkey();
    if !script.is_p2wpkh() {
        return None;
    }
    bitcoin::Address::from_script(&script, network)
        .ok()
        .map(|a| a.to_string())
}

impl HomeScreen {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle("Waiting for USB"),
            network: bitcoin::Network::Testnet,
        }
    }

    pub(crate) fn awaiting_approval(&self) -> bool {
        matches!(
            self.phase,
            Phase::Reviewing { .. } | Phase::DescriptorConfirmation(_)
        )
    }

    pub fn screen(&self) -> Screen {
        let rows = match &self.phase {
            Phase::Signed => {
                return Screen::new("Signed", [Line::text("Transaction signed")], "R: Done")
                    .success();
            }
            Phase::Reviewing { review, .. } => {
                return review
                    .as_ref()
                    .map_or_else(unavailable_screen, PsbtReview::screen);
            }
            Phase::ModeSelection(network) => [
                "Network mode".into(),
                network_name(*network).into(),
                "Local display only".into(),
                "Both:Confirm".into(),
                "".into(),
                "L:Cancel R:Toggle".into(),
            ],
            Phase::ReceivePending(_) => [
                "Receive".into(),
                "Deriving address...".into(),
                String::new(),
                String::new(),
                String::new(),
                "Both: Done".into(),
            ],
            Phase::ReceiveAddress { index, address } => receive_rows(self.network, *index, address),
            Phase::DescriptorConfirmation(_) => [
                "Watch-only".into(),
                "Host can see your".into(),
                "wallet addresses".into(),
                "Share wallet?".into(),
                String::new(),
                "L: No  Both: Allow".into(),
            ],
            phase => {
                let status = match phase {
                    Phase::Idle(status) => status,
                    Phase::Signing(_) => "Signing...",
                    Phase::Exporting(_) => "Exporting...",
                    _ => unreachable!(),
                };
                [
                    network_name(self.network).into(),
                    status.into(),
                    String::new(),
                    String::new(),
                    String::new(),
                    if matches!(phase, Phase::Idle(_)) {
                        "L:Mode R:Receive".into()
                    } else {
                        String::new()
                    },
                ]
            }
        };
        let [title, a, b, c, d, controls] = rows;
        let screen = Screen::new(title, [a, b, c, d].map(Line::text), controls).left_aligned();
        match &self.phase {
            Phase::ReceivePending(_) => screen.receiving(),
            Phase::Signing(_) | Phase::Exporting(_) => screen.working(),
            Phase::ReceiveAddress { .. } => screen.paged(),
            _ => screen,
        }
    }

    pub fn update(&mut self, message: Message, effects: &mut impl Effects) -> Option<AppModel> {
        match (&mut self.phase, message) {
            (Phase::Idle(_), Message::Next) => self.show_receive_address(0, effects),
            (Phase::Idle(_), Message::Back) => self.phase = Phase::ModeSelection(self.network),
            (Phase::ModeSelection(network), Message::Next) => {
                *network = if *network == bitcoin::Network::Regtest {
                    bitcoin::Network::Testnet
                } else {
                    bitcoin::Network::Regtest
                };
            }
            (Phase::ModeSelection(network), Message::Select) => {
                self.network = *network;
                self.phase = Phase::Idle("Waiting for USB");
            }
            (Phase::ModeSelection(_), Message::Back) => self.phase = Phase::Idle("Waiting for USB"),
            (Phase::ModeSelection(_), Message::PsbtReview { request_id, .. }) => {
                let _ = effects.send(SignerMessage::RejectPsbt { request_id });
            }
            (Phase::ModeSelection(_), Message::DescriptorReview { request_id }) => {
                let _ = effects.send(SignerMessage::RejectDescriptor { request_id });
            }
            (Phase::Signed, Message::Next) => {
                self.phase = Phase::Idle("Waiting for USB");
            }
            (Phase::ReceivePending(current), Message::ReceiveAddress { index, result })
                if *current == index =>
            {
                self.phase = match result {
                    Ok(address) => match display_address(&address, self.network) {
                        Some(address) => Phase::ReceiveAddress { index, address },
                        None => Phase::Idle("Address unavailable"),
                    },
                    Err(_) => Phase::Idle("Address unavailable"),
                };
            }
            (Phase::ReceiveAddress { index, .. }, Message::Next) if *index < LAST_RECEIVE_INDEX => {
                let next = *index + 1;
                self.show_receive_address(next, effects);
            }
            (Phase::ReceiveAddress { index, .. }, Message::Back) if *index != 0 => {
                let previous = *index - 1;
                self.show_receive_address(previous, effects);
            }
            (Phase::ReceivePending(_) | Phase::ReceiveAddress { .. }, Message::Select) => {
                self.phase = Phase::Idle("Waiting for USB");
            }
            (
                Phase::ReceivePending(_) | Phase::ReceiveAddress { .. },
                Message::PsbtReview { request_id, .. },
            ) => {
                let _ = effects.send(SignerMessage::RejectPsbt { request_id });
            }
            (
                Phase::ReceivePending(_) | Phase::ReceiveAddress { .. },
                Message::DescriptorReview { request_id },
            ) => {
                let _ = effects.send(SignerMessage::RejectDescriptor { request_id });
            }
            (Phase::Idle(_) | Phase::Signed, Message::PsbtReview { request_id, review }) => {
                self.phase = Phase::Reviewing {
                    request_id,
                    review: PsbtReview::new(review, self.network),
                };
            }
            (
                Phase::Reviewing {
                    review: Some(review),
                    ..
                },
                Message::Next,
            ) => review.next(),
            (Phase::Reviewing { request_id, review }, Message::Back) => {
                let cancel = review.as_mut().is_none_or(PsbtReview::back);
                if cancel
                    && effects
                        .send(SignerMessage::RejectPsbt {
                            request_id: *request_id,
                        })
                        .is_ok()
                {
                    self.phase = Phase::Idle("Transaction rejected");
                }
            }
            (
                Phase::Reviewing {
                    request_id,
                    review: Some(review),
                },
                Message::ConfirmSignHold,
            ) if review.can_sign() => {
                if effects
                    .send(SignerMessage::ApprovePsbt {
                        request_id: *request_id,
                    })
                    .is_ok()
                {
                    self.phase = Phase::Signing(*request_id);
                }
            }
            (
                Phase::Reviewing { request_id: id, .. }
                | Phase::Signing(id)
                | Phase::DescriptorConfirmation(id)
                | Phase::Exporting(id),
                Message::UsbCancelled { request_id },
            ) if *id == request_id => {
                self.phase = Phase::Idle("USB request ended");
            }
            (Phase::Signing(id), Message::PsbtSigned { request_id }) if *id == request_id => {
                self.phase = Phase::Signed;
            }
            (Phase::Signing(id), Message::PsbtFailed { request_id, error })
                if *id == request_id =>
            {
                self.phase = Phase::Idle(error);
            }
            (Phase::Idle(_), Message::PsbtFailed { error, .. }) => {
                self.phase = Phase::Idle(error);
            }
            (Phase::Idle(_) | Phase::Signed, Message::DescriptorReview { request_id }) => {
                self.phase = Phase::DescriptorConfirmation(request_id);
            }
            (Phase::DescriptorConfirmation(id), Message::Select) => {
                if effects
                    .send(SignerMessage::ApproveDescriptor { request_id: *id })
                    .is_ok()
                {
                    self.phase = Phase::Exporting(*id);
                }
            }
            (Phase::DescriptorConfirmation(id), Message::Back) => {
                if effects
                    .send(SignerMessage::RejectDescriptor { request_id: *id })
                    .is_ok()
                {
                    self.phase = Phase::Idle("Export rejected");
                }
            }
            (Phase::Exporting(id), Message::DescriptorFinished { request_id, status })
                if *id == request_id =>
            {
                self.phase = Phase::Idle(status);
            }
            _ => {}
        }
        None
    }

    fn show_receive_address(&mut self, index: u32, effects: &mut impl Effects) {
        if effects
            .send(SignerMessage::DeriveReceiveAddress { index })
            .is_ok()
        {
            self.phase = Phase::ReceivePending(index);
        }
    }
}

impl Default for HomeScreen {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::CommandQueueFull;

    struct LastCommand(Option<SignerMessage>);

    impl Effects for LastCommand {
        fn send(&mut self, command: SignerMessage) -> Result<(), CommandQueueFull> {
            self.0 = Some(command);
            Ok(())
        }
    }

    #[test]
    fn receive_shows_every_character_and_checks_response_index() {
        let address = "tb1qmkeqzr4mxnhpzayzwgxllg6jjs5w5ej0kyhwnp";
        let mut screen = HomeScreen::new();
        let mut effects = LastCommand(None);
        screen.update(Message::Next, &mut effects);
        assert_eq!(
            effects.0.take(),
            Some(SignerMessage::DeriveReceiveAddress { index: 0 })
        );
        screen.update(
            Message::ReceiveAddress {
                index: 1,
                result: Ok(address.into()),
            },
            &mut effects,
        );
        assert!(matches!(screen.phase, Phase::ReceivePending(0)));
        screen.update(
            Message::ReceiveAddress {
                index: 0,
                result: Ok(address.into()),
            },
            &mut effects,
        );
        let Phase::ReceiveAddress {
            index,
            address: shown,
        } = &screen.phase
        else {
            panic!("expected a receive address");
        };
        let rows = receive_rows(bitcoin::Network::Testnet, *index, shown);
        assert_eq!(rows[1], "Testnet #0");
        assert_eq!(rows[2..5].concat(), address);
        assert!(rows.iter().all(|row| row.len() <= 20));
        screen.update(Message::Back, &mut effects);
        assert!(effects.0.is_none());
        screen.update(Message::Next, &mut effects);
        assert_eq!(
            effects.0.take(),
            Some(SignerMessage::DeriveReceiveAddress { index: 1 })
        );
        screen.update(
            Message::ReceiveAddress {
                index: 1,
                result: Ok(address.into()),
            },
            &mut effects,
        );
        screen.update(Message::Back, &mut effects);
        assert_eq!(
            effects.0.take(),
            Some(SignerMessage::DeriveReceiveAddress { index: 0 })
        );
        screen.update(Message::Select, &mut effects);
        assert!(matches!(screen.phase, Phase::Idle(_)));
        assert!(effects.0.is_none());
    }

    #[test]
    fn receive_rejects_usb_review_without_leaving_the_screen() {
        let mut screen = HomeScreen::new();
        let mut effects = LastCommand(None);
        screen.update(Message::Next, &mut effects);
        screen.update(Message::DescriptorReview { request_id: 7 }, &mut effects);
        assert_eq!(
            effects.0.take(),
            Some(SignerMessage::RejectDescriptor { request_id: 7 })
        );
        screen.update(
            Message::ReceiveAddress {
                index: 0,
                result: Ok("tb1qmkeqzr4mxnhpzayzwgxllg6jjs5w5ej0kyhwnp".into()),
            },
            &mut effects,
        );
        assert!(matches!(
            screen.phase,
            Phase::ReceiveAddress { index: 0, .. }
        ));
        assert!(effects.0.is_none());
        screen.update(Message::Select, &mut effects);
        assert!(matches!(screen.phase, Phase::Idle(_)));
        assert!(effects.0.is_none());
    }
    #[test]
    fn mode_is_physical_volatile_and_receive_uses_selected_network() {
        let mut screen = HomeScreen::new();
        let mut effects = LastCommand(None);
        assert_eq!(screen.network, bitcoin::Network::Testnet);
        screen.update(Message::Back, &mut effects);
        screen.update(Message::Next, &mut effects);
        screen.update(Message::DescriptorReview { request_id: 3 }, &mut effects);
        assert_eq!(
            effects.0.take(),
            Some(SignerMessage::RejectDescriptor { request_id: 3 })
        );
        screen.update(Message::Select, &mut effects);
        assert_eq!(screen.network, bitcoin::Network::Regtest);
        screen.update(Message::Next, &mut effects);
        effects.0.take();
        screen.update(
            Message::ReceiveAddress {
                index: 0,
                result: Ok("tb1qmkeqzr4mxnhpzayzwgxllg6jjs5w5ej0kyhwnp".into()),
            },
            &mut effects,
        );
        let Phase::ReceiveAddress { index, address } = &screen.phase else {
            panic!("expected receive address")
        };
        assert!(address.starts_with("bcrt1q"));
        assert_eq!(address.len(), 44);
        let rows = receive_rows(screen.network, *index, address);
        assert_eq!(rows[1], "Regtest #0");
        assert_eq!(rows[2..5].concat(), *address);
        assert_eq!(HomeScreen::new().network, bitcoin::Network::Testnet);
        assert!(display_address("tb1qexample", bitcoin::Network::Regtest).is_none());
    }
}
