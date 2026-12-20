use buoyant::{match_view, view::prelude::*};
use embedded_graphics::pixelcolor::BinaryColor;

use crate::signals::{Message, SignerMessage};
use crate::ui::screens::{
    home_screen::HomeScreen, init_screen::InitScreen, loading_screen::LoadingScreen,
    pin_screen::PinScreen, restore_screen::RestoreScreen, seed_phrase_screen::SeedPhraseScreen,
};

// Keep fixed-size state inline to avoid allocation in firmware message handling.
#[allow(clippy::large_enum_variant)]
pub enum AppModel {
    Init(InitScreen),
    Restore(RestoreScreen),
    PasswordCreation(PinScreen),
    Loading(LoadingScreen),
    SeedPhrase(SeedPhraseScreen),
    Home(HomeScreen),
    Lock(PinScreen),
}

impl AppModel {
    pub fn inactivity_timeout(&self) -> Option<core::time::Duration> {
        match self {
            Self::Home(screen) => Some(core::time::Duration::from_secs(
                if screen.awaiting_approval() { 120 } else { 60 },
            )),
            _ => None,
        }
    }

    pub fn update(&mut self, message: Message, effects: &mut impl crate::signals::Effects) {
        log::info!("Received message: ");
        if let Message::PsbtReview { request_id, .. } = &message {
            if !matches!(self, AppModel::Home(_)) {
                effects
                    .send(SignerMessage::RejectPsbt {
                        request_id: *request_id,
                    })
                    .ok();
                return;
            }
        }
        if let Message::DescriptorReview { request_id } = &message {
            if !matches!(self, AppModel::Home(_)) {
                effects
                    .send(SignerMessage::RejectDescriptor {
                        request_id: *request_id,
                    })
                    .ok();
                return;
            }
        }
        if let Message::Lock = message {
            if !matches!(
                self,
                AppModel::Init(_)
                    | AppModel::Restore(_)
                    | AppModel::PasswordCreation(_)
                    | AppModel::SeedPhrase(_)
                    | AppModel::Lock(_)
            ) && effects.send(SignerMessage::Lock).is_ok()
            {
                *self = AppModel::Lock(PinScreen::new());
            }
            return;
        }

        let next = match self {
            AppModel::Init(screen) => screen.update(message, effects),
            AppModel::Restore(screen) => screen.update(message),
            AppModel::PasswordCreation(screen) => screen.update(message, true, effects),
            AppModel::Loading(screen) => screen.update(message, effects),
            AppModel::SeedPhrase(screen) => screen.update(message, effects),
            AppModel::Home(screen) => screen.update(message, effects),
            AppModel::Lock(screen) => screen.update(message, false, effects),
        };

        if let Some(new_model) = next {
            *self = new_model;
        }
    }

    pub fn view(&self) -> impl View<BinaryColor, AppModel> + use<> {
        match_view!(
            self,
            {
                AppModel::Init(screen) => screen.view(),
                AppModel::Restore(screen) => screen.view(),
                AppModel::PasswordCreation(screen) => screen.view(true),
                AppModel::Loading(screen) => screen.view(),
                AppModel::SeedPhrase(screen) => screen.view(),
                AppModel::Home(screen) => screen.view(),
                AppModel::Lock(screen) => screen.view(false),
            }
        )
    }
}
