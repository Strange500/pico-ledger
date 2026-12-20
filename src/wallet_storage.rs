use embassy_rp::{
    flash::{Blocking, Flash, ERASE_SIZE, PAGE_SIZE},
    peripherals::FLASH,
    Peri,
};
use pico_ledger_core::wallet::{Wallet, WALLET_RECORD_LEN};

const FLASH_SIZE: usize = 4 * 1024 * 1024;
// Match the WALLET region in memory.x. Test and regular firmware use different sectors.
const SLOT: u32 = (FLASH_SIZE
    - if cfg!(feature = "test-mode") {
        ERASE_SIZE
    } else {
        2 * ERASE_SIZE
    }) as u32;
const MARKER: u32 = SLOT + PAGE_SIZE as u32;
const COMMITTED: [u8; 16] = [0; 16];

pub(crate) struct WalletStorage(Flash<'static, FLASH, Blocking, FLASH_SIZE>);

impl WalletStorage {
    pub(crate) fn new(flash: Peri<'static, FLASH>) -> Self {
        Self(Flash::new_blocking(flash))
    }

    pub(crate) fn load(&mut self) -> Result<Option<Wallet>, &'static str> {
        self.record()?
            .as_ref()
            .map(Wallet::from_encrypted_record)
            .transpose()
    }

    fn record(&mut self) -> Result<Option<[u8; WALLET_RECORD_LEN]>, &'static str> {
        let mut marker = [0; COMMITTED.len()];
        self.0
            .blocking_read(MARKER, &mut marker)
            .map_err(|_| "Wallet flash read failed")?;
        if marker.iter().all(|&b| b == 0xff) {
            return Ok(None);
        }
        let mut record = [0; WALLET_RECORD_LEN];
        self.0
            .blocking_read(SLOT, &mut record)
            .map_err(|_| "Wallet flash read failed")?;
        Ok(Some(record))
    }

    pub(crate) fn save(&mut self, record: &[u8; WALLET_RECORD_LEN]) -> Result<(), &'static str> {
        if let Some(existing) = self.record()? {
            return if existing == *record {
                Ok(())
            } else {
                Err("Wallet already saved")
            };
        }

        self.0
            .blocking_erase(SLOT, SLOT + ERASE_SIZE as u32)
            .map_err(|_| "Wallet flash erase failed")?;
        self.0
            .blocking_write(SLOT, record)
            .map_err(|_| "Wallet flash write failed")?;
        let mut written = [0; WALLET_RECORD_LEN];
        self.0
            .blocking_read(SLOT, &mut written)
            .map_err(|_| "Wallet flash read failed")?;
        if &written != record {
            return Err("Wallet flash verify failed");
        }

        // Put the marker on its own page. Any programmed bit is safe to accept
        // after power loss because the record was read back before writing it.
        self.0
            .blocking_write(MARKER, &COMMITTED)
            .map_err(|_| "Wallet flash commit failed")?;
        if self.record()?.as_ref() != Some(record) {
            return Err("Wallet flash commit verify failed");
        }
        Ok(())
    }
}
