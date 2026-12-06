mod commands;
mod helpers;

use crate::{
    commands::{ChatPreferences, InstagramDomainChoice},
    helpers::send_message_with_retry,
};
use dotenv::dotenv;
use regex::Regex;
use std::collections::HashMap;
use teloxide::{
    prelude::*,
    types::{Me, ReplyParameters},
};

#[tokio::main]
async fn main() {
    dotenv().ok();

    pretty_env_logger::init();
    log::info!("Starting embeds bot....");

    let bot = Bot::from_env();

    teloxide::repl(bot, answer).await;

    async fn answer(bot: Bot, msg: Message, me: Me) -> ResponseResult<()> {
        let text = msg.text().unwrap_or_default();
        let chat_id = msg.chat.id.0;
        helpers::load_preferences(chat_id);
        let mut chat_preferences: HashMap<i64, ChatPreferences> = HashMap::new();
        let preferences = chat_preferences
            .entry(chat_id)
            .or_insert_with(|| helpers::load_preferences(chat_id));

        log::info!("Received message: {}", text);

        commands::handler(bot.clone(), msg.clone(), me.username(), preferences).await?;

        let instagram_domain_str = match preferences.instagram_domain {
            InstagramDomainChoice::Ddinstagram => "ddinstagram.com",
            InstagramDomainChoice::Kkinstagram => "kkinstagram.com",
            InstagramDomainChoice::Instagramez => "instagramez.com",
            InstagramDomainChoice::Kksave => "kksave.com",
            InstagramDomainChoice::Zzinstagram => "zzinstagram.com",
        };
        let instagram_replacement = format!("${{prefix}}https://{instagram_domain_str}/${{chunk}}");

        let url_patterns = vec![
            (
                Regex::new(r#"(?i)(?P<prefix>^|[\s(<\[{"'])https?://(?:(?:www|mobile|m)\.)?twitter\.com/(?P<chunk>[^\s?]+)(?:\?\S*)?"#).unwrap(),
                "${prefix}https://vxtwitter.com/${chunk}",
                &preferences.embed_twitter,
            ),
            (
                Regex::new(r#"(?i)(?P<prefix>^|[\s(<\[{"'])https?://(?:(?:www|m)\.|(?P<subd>(?:vm|vt)\.))?tiktok\.com/(?P<chunk>[^\s?]+)(?:\?\S*)?"#).unwrap(),
                "${prefix}https://${subd}kktiktok.com/${chunk}",
                &preferences.embed_tiktok,
            ),
            (
                Regex::new(r#"(?i)(?P<prefix>^|[\s(<\[{"'])https?://(?:(?:www|m)\.)?instagram\.com/(?P<chunk>[^\s?]+)(?:\?\S*)?"#).unwrap(),
                &instagram_replacement,
                &preferences.embed_instagram,
            ),
            (
                Regex::new(r#"(?i)(?P<prefix>^|[\s(<\[{"'])https?://(?:(?:www|mobile|m)\.)?x\.com/(?P<chunk>[^\s?]+)(?:\?\S*)?"#).unwrap(),
                "${prefix}https://fixvx.com/${chunk}",
                &preferences.embed_x,
            ),
        ];

        let anti_url_patterns = [
            Regex::new(r#"(?i)(?:^|[\s(<\[{"'])https?://(?:(?:www|mobile|m)\.)?(?:twitter|x)\.com/i/events/\S+"#).unwrap(),
            Regex::new(r#"(?i)(?:^|[\s(<\[{"'])https?://(?:(?:www|mobile|m)\.)?(?:twitter|x)\.com/i/spaces/\S+"#).unwrap(),
        ];

        for (re, replacement, enabled) in url_patterns {
            if *enabled
                && re.is_match(text)
                && !anti_url_patterns.iter().any(|re| re.is_match(text))
            {
                log::info!("URL detected: {}", text);
                let new_url = re.replace(text, replacement);
                log::info!("New URL: {}", new_url);
                let _ = send_message_with_retry(
                    bot.send_message(msg.chat.id, new_url)
                        .reply_parameters(ReplyParameters::new(msg.id)),
                )
                .await?;
                break;
            }
        }

        Ok(())
    }
}
