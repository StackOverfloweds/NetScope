//! Which service a host name belongs to.

use super::Category::{self, *};

/// The longest matching ending wins, so `mail.google.com` is not just Google.
const SERVICES: &[(&str, Category, &[&str])] = &[
    (
        "YouTube",
        Video,
        &[
            "youtube.com",
            "youtu.be",
            "ytimg.com",
            "googlevideo.com",
            "youtube-nocookie.com",
            "youtubekids.com",
            "youtube.googleapis.com",
            "youtubei.googleapis.com",
            "youtubeembeddedplayer.googleapis.com",
        ],
    ),
    (
        "TikTok",
        Video,
        &[
            "tiktok.com",
            "tiktokv.com",
            "tiktokv.us",
            "tiktokw.us",
            "tiktokcdn.com",
            "tiktokcdn-us.com",
            "tiktokcdn-eu.com",
            "ttwstatic.com",
            "ttlivecdn.com",
            "musical.ly",
            "muscdn.com",
            "byteoversea.com",
            "ibytedtos.com",
            "ibyteimg.com",
        ],
    ),
    ("Netflix", Video, &["netflix.com", "nflxvideo.net", "nflximg.net", "nflxext.com", "nflxso.net"]),
    ("Disney+", Video, &["disneyplus.com", "disney-plus.net", "dssott.com", "bamgrid.com", "hotstar.com"]),
    ("Prime Video", Video, &["primevideo.com", "aiv-cdn.net", "aiv-delivery.net", "amazonvideo.com"]),
    ("Twitch", Video, &["twitch.tv", "ttvnw.net", "jtvnw.net"]),
    ("Vidio", Video, &["vidio.com"]),
    ("Viu", Video, &["viu.com"]),
    ("WeTV", Video, &["wetv.vip", "wetvinfo.com"]),
    ("iQIYI", Video, &["iq.com", "iqiyi.com"]),
    ("Bilibili", Video, &["bilibili.com", "bilibili.tv", "bilivideo.com", "hdslb.com"]),
    ("Instagram", Social, &["instagram.com", "cdninstagram.com", "ig.me"]),
    ("Threads", Social, &["threads.net", "threads.com"]),
    ("Facebook", Social, &["facebook.com", "fbcdn.net", "fb.com", "fb.me", "fb.watch", "fbsbx.com"]),
    ("X (Twitter)", Social, &["twitter.com", "x.com", "twimg.com", "t.co"]),
    ("Reddit", Social, &["reddit.com", "redd.it", "redditmedia.com", "redditstatic.com"]),
    ("Pinterest", Social, &["pinterest.com", "pinimg.com"]),
    ("Snapchat", Social, &["snapchat.com", "sc-cdn.net", "snapkit.com"]),
    ("LinkedIn", Social, &["linkedin.com", "licdn.com"]),
    ("WhatsApp", Messaging, &["whatsapp.com", "whatsapp.net", "wa.me"]),
    ("Messenger", Messaging, &["messenger.com", "m.me", "edge-chat.facebook.com", "mqtt-mini.facebook.com"]),
    ("Telegram", Messaging, &["telegram.org", "telegram.me", "t.me", "telesco.pe", "telegra.ph"]),
    (
        "Discord",
        Messaging,
        &["discord.com", "discord.gg", "discordapp.com", "discordapp.net", "discord.media"],
    ),
    ("LINE", Messaging, &["line.me", "line-apps.com", "line-scdn.net", "naver.jp"]),
    ("Signal", Messaging, &["signal.org", "whispersystems.org"]),
    ("Spotify", Music, &["spotify.com", "scdn.co", "spotifycdn.com", "pscdn.co"]),
    ("SoundCloud", Music, &["soundcloud.com", "sndcdn.com"]),
    ("JOOX", Music, &["joox.com"]),
    ("Apple Music", Music, &["music.apple.com", "itunes.apple.com"]),
    ("YouTube Music", Music, &["music.youtube.com"]),
    ("Mobile Legends", Games, &["mobilelegends.com", "moontontech.com", "moonton.com"]),
    ("PUBG", Games, &["pubgmobile.com", "pubg.com", "igamecj.com"]),
    ("Free Fire", Games, &["freefiremobile.com", "ff.garena.com", "garena.com", "garenanow.com"]),
    ("Roblox", Games, &["roblox.com", "rbxcdn.com"]),
    ("Steam", Games, &["steampowered.com", "steamcommunity.com", "steamstatic.com", "steamcontent.com"]),
    ("PlayStation", Games, &["playstation.com", "playstation.net", "sonyentertainmentnetwork.com"]),
    ("Xbox", Games, &["xbox.com", "xboxlive.com"]),
    ("Epic Games", Games, &["epicgames.com", "epicgames.dev", "unrealengine.com"]),
    ("Genshin Impact / HoYoverse", Games, &["hoyoverse.com", "mihoyo.com"]),
    ("Minecraft", Games, &["minecraft.net", "mojang.com", "minecraftservices.com"]),
    (
        "Shopee",
        Shopping,
        &["shopee.co.id", "shopee.com", "shopeemobile.com", "shopee.io", "susercontent.com"],
    ),
    ("Tokopedia", Shopping, &["tokopedia.com", "tokopedia.net"]),
    ("Lazada", Shopping, &["lazada.co.id", "lazada.com", "lazcdn.com", "slatic.net"]),
    ("Blibli", Shopping, &["blibli.com"]),
    ("Bukalapak", Shopping, &["bukalapak.com"]),
    ("Amazon", Shopping, &["amazon.com", "media-amazon.com", "ssl-images-amazon.com"]),
    ("Gojek", Shopping, &["gojek.com", "gojekapi.com", "go-jek.com", "gojek.co.id"]),
    ("Grab", Shopping, &["grab.com", "grabtaxi.com"]),
    ("Traveloka", Shopping, &["traveloka.com"]),
    ("Google Search", Web, &["google.com"]),
    ("Bing", Web, &["bing.com"]),
    ("DuckDuckGo", Web, &["duckduckgo.com"]),
    ("Wikipedia", Web, &["wikipedia.org", "wikimedia.org"]),
    ("Gmail", Work, &["mail.google.com", "gmail.com", "gmail.googleapis.com", "googlemail.com"]),
    (
        "Google Drive and Docs",
        Work,
        &[
            "drive.google.com",
            "docs.google.com",
            "sheets.google.com",
            "drive.googleapis.com",
            "slides.google.com",
        ],
    ),
    ("Google Meet", Work, &["meet.google.com", "meetings.googleapis.com"]),
    ("Google Maps", Work, &["maps.google.com", "maps.googleapis.com", "maps.gstatic.com"]),
    ("Google Classroom", Work, &["classroom.google.com"]),
    ("Zoom", Work, &["zoom.us", "zoom.com"]),
    (
        "Microsoft Teams",
        Work,
        &["teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft", "skype.com"],
    ),
    (
        "Microsoft 365",
        Work,
        &[
            "office.com",
            "office365.com",
            "office.net",
            "outlook.com",
            "sharepoint.com",
            "onedrive.com",
            "live.com",
        ],
    ),
    ("GitHub", Work, &["github.com", "githubusercontent.com", "githubassets.com", "github.io"]),
    ("Canva", Work, &["canva.com"]),
    ("Notion", Work, &["notion.so", "notion.com"]),
    ("ChatGPT", Work, &["chatgpt.com", "openai.com", "oaistatic.com", "oaiusercontent.com"]),
    ("Gemini", Work, &["gemini.google.com", "bard.google.com"]),
    ("CapCut", Work, &["capcut.com", "capcutapi.com"]),
    (
        "Encrypted DNS",
        Hidden,
        &[
            "dns.google",
            "cloudflare-dns.com",
            "one.one.one.one",
            "dns.quad9.net",
            "doh.opendns.com",
            "dns.adguard-dns.com",
            "dns.adguard.com",
            "nextdns.io",
            "doh.cleanbrowsing.org",
            "controld.com",
        ],
    ),
    ("iCloud Private Relay", Hidden, &["mask.icloud.com", "mask-h2.icloud.com", "mask-api.icloud.com"]),
    (
        "VPN",
        Hidden,
        &[
            "nordvpn.com",
            "expressvpn.com",
            "surfshark.com",
            "protonvpn.com",
            "protonvpn.ch",
            "tunnelbear.com",
            "cloudflareclient.com",
            "windscribe.com",
        ],
    ),
    ("Hidden websites", Hidden, &["cloudflare-ech.com"]),
    // These are recognized by their addresses or ports, and not by a name.
    ("Local network", Local, &[]),
    ("Whole Internet connection", Unknown, &[]),
    // Every server of Google has such a name, whatever it is used for.
    ("Google (YouTube, Search and others)", Web, &["1e100.net"]),
    ("Remote access", Work, &[]),
    ("DNS", Background, &[]),
    ("Google Play", Background, &["play.google.com", "play.googleapis.com", "android.clients.google.com"]),
    (
        "Google services",
        Background,
        &[
            "googleapis.com",
            "gstatic.com",
            "googleusercontent.com",
            "ggpht.com",
            "gvt1.com",
            "gvt2.com",
            "clients.google.com",
            "clients1.google.com",
            "clients2.google.com",
            "clients3.google.com",
            "clients4.google.com",
            "clients5.google.com",
            "clients6.google.com",
            "mtalk.google.com",
            "connectivitycheck.android.com",
            "android.com",
            "time.google.com",
            "accounts.google.com",
        ],
    ),
    (
        "Apple services",
        Background,
        &["apple.com", "icloud.com", "apple-dns.net", "aaplimg.com", "mzstatic.com", "cdn-apple.com"],
    ),
    (
        "Microsoft services",
        Background,
        &[
            "microsoft.com",
            "windowsupdate.com",
            "windows.com",
            "windows.net",
            "msftconnecttest.com",
            "msftncsi.com",
            "microsoftonline.com",
            "msedge.net",
            "msn.com",
        ],
    ),
    (
        "Phone maker services",
        Background,
        &[
            "samsung.com",
            "samsungcloud.com",
            "samsungdm.com",
            "samsungapps.com",
            "samsungosp.com",
            "xiaomi.com",
            "xiaomi.net",
            "miui.com",
            "mi.com",
            "oppomobile.com",
            "heytapmobile.com",
            "heytapmobi.com",
            "realme.com",
            "vivo.com",
            "vivoglobal.com",
            "huawei.com",
            "hicloud.com",
            "dbankcloud.com",
        ],
    ),
    (
        "Shared content servers",
        Background,
        &[
            "cloudfront.net",
            "akamai.net",
            "akamaiedge.net",
            "akamaized.net",
            "akamaihd.net",
            "edgekey.net",
            "edgesuite.net",
            "fastly.net",
            "fastlylb.net",
            "cloudflare.com",
            "cloudflare.net",
            "amazonaws.com",
            "azureedge.net",
            "trafficmanager.net",
            "jsdelivr.net",
            "cdnjs.com",
        ],
    ),
    (
        "Ads and statistics",
        Background,
        &[
            "doubleclick.net",
            "googlesyndication.com",
            "googleadservices.com",
            "googletagmanager.com",
            "googletagservices.com",
            "google-analytics.com",
            "app-measurement.com",
            "crashlytics.com",
            "firebaselogging-pa.googleapis.com",
            "connect.facebook.net",
            "appsflyer.com",
            "appsflyersdk.com",
            "adjust.com",
            "branch.io",
            "unity3d.com",
            "applovin.com",
            "criteo.com",
            "criteo.net",
            "scorecardresearch.com",
            "taboola.com",
            "outbrain.com",
            "adnxs.com",
            "sentry.io",
            "amplitude.com",
            "mixpanel.com",
            "byteglb.com",
        ],
    ),
    ("Clock", Background, &["ntp.org", "time.windows.com", "time.apple.com", "ntp.ubuntu.com"]),
];

/// Endings that several sites share, so that `news.example.co.id` becomes `example.co.id`.
const SHARED_SECOND_LEVEL: &[&str] = &[
    "ac", "biz", "co", "com", "desa", "edu", "go", "gob", "gov", "mil", "my", "ne", "net", "or", "org",
    "sch", "web",
];

/// Names that only mean something inside the local network.
const LOCAL: &[&str] =
    &["arpa", "corp", "home", "internal", "invalid", "lan", "local", "localdomain", "localhost", "test"];

fn is_within(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// What a name belongs to. `label` is a service, or only the site for everything else, because the
/// full name could tell more than which site it was.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Recognized {
    pub label: String,
    pub is_known: bool,
}

/// `None` for local names and for what is no name of a site.
pub fn recognize(name: &str) -> Option<Recognized> {
    let host = name.trim_end_matches('.').to_ascii_lowercase();
    let known = |label: &str| Some(Recognized { label: label.into(), is_known: true });
    // These also use the servers of Facebook, under their own names.
    if is_within(&host, "fbcdn.net") {
        for (start, service) in [("instagram", "Instagram"), ("whatsapp", "WhatsApp")] {
            if host.strip_prefix(start).is_some_and(|rest| rest.starts_with(['.', '-'])) {
                return known(service);
            }
        }
    }
    let best = SERVICES
        .iter()
        .flat_map(|(service, _, domains)| domains.iter().map(move |domain| (*service, *domain)))
        .filter(|(_, domain)| is_within(&host, domain))
        .max_by_key(|(_, domain)| domain.len());
    if let Some((service, _)) = best {
        return known(service);
    }
    let labels: Vec<&str> = host.split('.').collect();
    let (&last, rest) = labels.split_last()?;
    let is_site = |label: &&str| {
        !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if rest.is_empty() || LOCAL.contains(&last) || !labels.iter().all(is_site) {
        return None;
    }
    let has_shared_ending =
        last.len() == 2 && labels.len() > 2 && SHARED_SECOND_LEVEL.contains(&labels[labels.len() - 2]);
    let site = labels[labels.len() - if has_shared_ending { 3 } else { 2 }..].join(".");
    if rest == ["www", "google"] || (rest.contains(&"google") && site.starts_with("google.")) {
        return known("Google Search");
    }
    Some(Recognized { label: site, is_known: false })
}

/// The category of a service that was stored under this name.
pub fn category_of(label: &str, is_known: bool) -> Category {
    SERVICES
        .iter()
        .find(|(service, ..)| is_known && *service == label)
        .map_or(Unknown, |(_, category, _)| *category)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn label(name: &str) -> Option<(String, Category)> {
        recognize(name).map(|found| (found.label.clone(), category_of(&found.label, found.is_known)))
    }

    #[test]
    fn recognizes_services() {
        for (name, service, category) in [
            ("rr3---sn-abc.googlevideo.com", "YouTube", Video),
            ("music.youtube.com.", "YouTube Music", Music),
            ("V16-webapp.TikTok.com", "TikTok", Video),
            ("instagram.fcgk1-1.fna.fbcdn.net", "Instagram", Social),
            ("whatsapp-cdn-shv-01-sin6.fbcdn.net", "WhatsApp", Messaging),
            ("scontent.xx.fbcdn.net", "Facebook", Social),
            ("connect.facebook.net", "Ads and statistics", Background),
            ("mmg.whatsapp.net", "WhatsApp", Messaging),
            ("mail.google.com", "Gmail", Work),
            ("www.google.com", "Google Search", Web),
            ("www.google.co.id", "Google Search", Web),
            ("connectivitycheck.gstatic.com", "Google services", Background),
            ("mask.icloud.com", "iCloud Private Relay", Hidden),
        ] {
            assert_eq!(label(name), Some((service.to_owned(), category)), "{name}");
        }
    }

    #[test]
    fn a_similar_name_is_not_the_service() {
        assert_eq!(label("notyoutube.com"), Some(("notyoutube.com".into(), Unknown)));
        assert_eq!(label("youtube.com.example.net"), Some(("example.net".into(), Unknown)));
        assert_eq!(label("netflix.co"), Some(("netflix.co".into(), Unknown)));
    }

    #[test]
    fn only_the_site_of_an_unknown_name_is_kept() {
        assert_eq!(label("private-topic.blog.example.com"), Some(("example.com".into(), Unknown)));
        assert_eq!(label("news.example.co.id"), Some(("example.co.id".into(), Unknown)));
        assert_eq!(label("example.id"), Some(("example.id".into(), Unknown)));
    }

    #[test]
    fn local_names_are_ignored() {
        for name in [
            "printer.local",
            "router.lan",
            "1.2.0.192.in-addr.arpa",
            "localhost",
            "wpad",
            "",
            "a b.com",
            "a..com",
        ] {
            assert_eq!(recognize(name), None, "{name}");
        }
    }

    #[test]
    fn no_service_or_domain_is_listed_twice() {
        let mut seen = std::collections::HashSet::new();
        for (service, _, domains) in SERVICES {
            assert!(seen.insert(*service), "{service}");
            assert!(domains.iter().all(|domain| seen.insert(domain)), "{service}");
        }
    }
}
