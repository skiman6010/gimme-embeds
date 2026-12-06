use crate::helpers::{
    get_preferences, save_preferences, send_message_with_retry, PreferencesStore,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use teloxide::{prelude::*, utils::command::BotCommands};
#[derive(BotCommands, Clone)]
#[command(
    rename_rule = "lowercase",
    description = "These commands are supported: "
)]
pub enum Command {
    #[command(description = "Display this text.")]
    Help,
    #[command(description = "Enable twitter embeds.")]
    EnableTwitter,
    #[command(description = "Disable twitter embeds.")]
    DisableTwitter,
    #[command(description = "Enable tiktok embeds.")]
    EnableTiktok,
    #[command(description = "Disable tiktok embeds.")]
    DisableTiktok,
    #[command(description = "Enable instagram embeds.")]
    EnableInstagram,
    #[command(description = "Disable instagram embeds.")]
    DisableInstagram,
    #[command(description = "Enable 𝕏 embeds.")]
    EnableX,
    #[command(description = "Disable 𝕏 embeds.")]
    DisableX,
    #[command(description = "Use ddinstagram.com for Instagram embeds.")]
    UseDdInstagram,
    #[command(description = "Use kkinstagram.com for Instagram embeds.")]
    UseKkInstagram,
    #[command(description = "Use instagramez.com for Instagram embeds.")]
    UseInstagramez,
    #[command(description = "Use kksave.com for Instagram embeds.")]
    UseKksave,
    #[command(description = "Use zzinstagram.com for Instagram embeds.")]
    UseZzInstagram,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default)]
pub enum InstagramDomainChoice {
    Ddinstagram,
    #[default]
    Kkinstagram,
    Instagramez,
    Kksave,
    Zzinstagram,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct ChatPreferences {
    pub embed_twitter: bool,
    pub embed_tiktok: bool,
    pub embed_instagram: bool,
    pub embed_x: bool,
    #[serde(default)] // Ensure new field has a default for old stored preferences
    pub instagram_domain: InstagramDomainChoice,
}

pub async fn handler(
    bot: Bot,
    msg: Message,
    cmd: Command,
    store: PreferencesStore,
) -> ResponseResult<()> {
    if matches!(cmd, Command::Help) {
        send_message_with_retry(bot.send_message(msg.chat.id, Command::descriptions().to_string()))
            .await?;
        return Ok(());
    }

    let chat_id = msg.chat.id.0;
    let mut preferences = get_preferences(&store, chat_id).await;

    let reply = match cmd {
        Command::Help => unreachable!(),
        Command::EnableTwitter => {
            preferences.embed_twitter = true;
            "Twitter embeds enabled."
        }
        Command::DisableTwitter => {
            preferences.embed_twitter = false;
            "Twitter embeds disabled."
        }
        Command::EnableTiktok => {
            preferences.embed_tiktok = true;
            "Tiktok embeds enabled."
        }
        Command::DisableTiktok => {
            preferences.embed_tiktok = false;
            "Tiktok embeds disabled."
        }
        Command::EnableInstagram => {
            preferences.embed_instagram = true;
            "Instagram embeds enabled."
        }
        Command::DisableInstagram => {
            preferences.embed_instagram = false;
            "Instagram embeds disabled."
        }
        Command::EnableX => {
            preferences.embed_x = true;
            "𝕏 embeds enabled."
        }
        Command::DisableX => {
            preferences.embed_x = false;
            "𝕏 embeds disabled."
        }
        Command::UseDdInstagram => {
            preferences.instagram_domain = InstagramDomainChoice::Ddinstagram;
            "Instagram embeds will use ddinstagram.com."
        }
        Command::UseKkInstagram => {
            preferences.instagram_domain = InstagramDomainChoice::Kkinstagram;
            "Instagram embeds will use kkinstagram.com."
        }
        Command::UseInstagramez => {
            preferences.instagram_domain = InstagramDomainChoice::Instagramez;
            "Instagram embeds will use instagramez.com."
        }
        Command::UseKksave => {
            preferences.instagram_domain = InstagramDomainChoice::Kksave;
            "Instagram embeds will use kksave.com."
        }
        Command::UseZzInstagram => {
            preferences.instagram_domain = InstagramDomainChoice::Zzinstagram;
            "Instagram embeds will use zzinstagram.com."
        }
    };

    save_preferences(chat_id, &preferences).map_err(Arc::new)?;
    store.write().await.insert(chat_id, preferences);
    send_message_with_retry(bot.send_message(msg.chat.id, reply)).await?;

    Ok(())
}
