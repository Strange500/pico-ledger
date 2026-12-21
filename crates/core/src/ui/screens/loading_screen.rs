use crate::ui::screens::pin_screen::PinScreen;

use crate::signals::Message;
use crate::ui::screen::{Line, Screen};
use crate::ui::screens::home_screen::HomeScreen;
use crate::ui::screens::seed_phrase_screen::SeedPhraseScreen;
use crate::ui::state::AppModel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingReason {
    GeneratingSeedPhrase,
    RetryGeneration,
    CheckingPassword,
    RestoringWallet,
    RetryRestoreSave,
    StorageFault,
}

pub struct LoadingScreen {
    loading_reason: LoadingReason,
}

impl LoadingScreen {
    pub fn new(loading_reason: LoadingReason) -> Self {
        Self { loading_reason }
    }

    pub fn screen(&self) -> Screen {
        let (title, status) = match self.loading_reason {
            LoadingReason::GeneratingSeedPhrase => ("Please wait", "Creating wallet..."),
            LoadingReason::RetryGeneration => ("Wallet setup", "Could not create"),
            LoadingReason::CheckingPassword => ("Please wait", "Checking code..."),
            LoadingReason::RestoringWallet => ("Please wait", "Saving wallet..."),
            LoadingReason::RetryRestoreSave => ("Wallet storage", "Save failed"),
            LoadingReason::StorageFault => ("Wallet storage", "Storage unavailable"),
        };
        let screen = Screen::new(
            title,
            [Line::text(status)],
            match self.loading_reason {
                LoadingReason::RetryRestoreSave => "R: Retry save",
                LoadingReason::RetryGeneration => "R: Restart setup",
                _ => "",
            },
        );
        match self.loading_reason {
            LoadingReason::GeneratingSeedPhrase
            | LoadingReason::CheckingPassword
            | LoadingReason::RestoringWallet => screen.working(),
            _ => screen,
        }
    }

    pub fn update(
        &mut self,
        message: Message,
        effects: &mut impl crate::signals::Effects,
    ) -> Option<AppModel> {
        match message {
            Message::SeedPhraseGenerated(words) => {
                if self.loading_reason == LoadingReason::GeneratingSeedPhrase {
                    Some(AppModel::SeedPhrase(SeedPhraseScreen::new(words)))
                } else {
                    None
                }
            }
            Message::SeedPhraseFailed
                if self.loading_reason == LoadingReason::GeneratingSeedPhrase =>
            {
                self.loading_reason = LoadingReason::RetryGeneration;
                None
            }
            Message::Next if self.loading_reason == LoadingReason::RetryGeneration => {
                Some(AppModel::PasswordCreation(PinScreen::new()))
            }
            Message::PasswordChecked(is_valid) => {
                if self.loading_reason == LoadingReason::CheckingPassword {
                    if is_valid {
                        Some(AppModel::Home(HomeScreen::new()))
                    } else {
                        Some(AppModel::Lock(PinScreen::with_error()))
                    }
                } else {
                    None
                }
            }
            Message::WalletSaved(true) if self.loading_reason == LoadingReason::RestoringWallet => {
                Some(AppModel::Lock(PinScreen::new()))
            }
            Message::WalletSaved(false)
                if self.loading_reason == LoadingReason::RestoringWallet =>
            {
                self.loading_reason = LoadingReason::RetryRestoreSave;
                None
            }
            Message::RestoreRejected if self.loading_reason == LoadingReason::RestoringWallet => {
                Some(AppModel::Loading(Self::new(LoadingReason::StorageFault)))
            }
            Message::Next if self.loading_reason == LoadingReason::RetryRestoreSave => {
                if effects
                    .send(crate::signals::SignerMessage::SaveWallet)
                    .is_ok()
                {
                    self.loading_reason = LoadingReason::RestoringWallet;
                }
                None
            }
            _ => None,
        }
    }
}
