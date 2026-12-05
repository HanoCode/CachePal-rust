/// 人工整理的中文简介；key 为 bundle ID、应用名或 cask token 的小写形式。
pub fn curated_description(bundle_id: &str, name: &str) -> String {
    let keys: Vec<String> = vec![
        bundle_id.trim().to_lowercase(),
        name.trim().to_lowercase(),
        name.trim().trim_end_matches(".app").to_lowercase(),
    ];
    for key in keys {
        if key.is_empty() {
            continue;
        }
        if let Some(v) = lookup_curated(&key) {
            return v.to_string();
        }
    }
    String::new()
}

static CURATED: &[(&str, &str)] = &[
    (
        "com.google.chrome",
        "Google Chrome 网页浏览器，用于访问网站与运行网页应用。",
    ),
    (
        "com.google.chrome.canary",
        "Chrome Canary，Chrome 的每日构建版，供尝鲜和兼容性测试。",
    ),
    (
        "com.apple.safari",
        "Safari 浏览器，macOS 自带的网页浏览器。",
    ),
    ("com.microsoft.edgemac", "Microsoft Edge 网页浏览器。"),
    (
        "org.mozilla.firefox",
        "Firefox 网页浏览器，主打隐私与开放标准。",
    ),
    (
        "com.brave.browser",
        "Brave 浏览器，内置广告拦截与隐私保护。",
    ),
    (
        "google chrome",
        "Google Chrome 网页浏览器，用于访问网站与运行网页应用。",
    ),
    ("safari", "Safari 浏览器，macOS 自带的网页浏览器。"),
    ("microsoft edge", "Microsoft Edge 网页浏览器。"),
    ("firefox", "Firefox 网页浏览器，主打隐私与开放标准。"),
    ("brave browser", "Brave 浏览器，内置广告拦截与隐私保护。"),
    (
        "com.microsoft.vscode",
        "Visual Studio Code 代码编辑器，支持多种语言与扩展插件。",
    ),
    ("com.sublimetext.4", "Sublime Text 轻量级代码编辑器。"),
    (
        "com.jetbrains.goland",
        "GoLand，JetBrains 出品的 Go 语言集成开发环境。",
    ),
    (
        "com.jetbrains.intellij",
        "IntelliJ IDEA，Java / Kotlin 集成开发环境。",
    ),
    ("com.jetbrains.pycharm", "PyCharm，Python 集成开发环境。"),
    (
        "com.jetbrains.webstorm",
        "WebStorm，JavaScript / TypeScript 前端集成开发环境。",
    ),
    (
        "com.apple.xcode",
        "Xcode，Apple 官方的 macOS / iOS 应用开发工具。",
    ),
    (
        "com.docker.docker",
        "Docker Desktop，用于构建和运行容器化应用。",
    ),
    ("com.postmanlabs.mac", "Postman，API 接口调试与协作工具。"),
    (
        "visual studio code",
        "Visual Studio Code 代码编辑器，支持多种语言与扩展插件。",
    ),
    ("sublime text", "Sublime Text 轻量级代码编辑器。"),
    ("xcode", "Xcode，Apple 官方的 macOS / iOS 应用开发工具。"),
    (
        "docker desktop",
        "Docker Desktop，用于构建和运行容器化应用。",
    ),
    ("postman", "Postman，API 接口调试与协作工具。"),
    ("android studio", "Android Studio，安卓应用集成开发环境。"),
    (
        "com.tinyspeck.slackmacgap",
        "Slack，团队即时通讯与协作平台。",
    ),
    ("com.slack.slack", "Slack，团队即时通讯与协作平台。"),
    ("us.zoom.xos", "Zoom，视频会议与在线协作工具。"),
    (
        "com.microsoft.teams2",
        "Microsoft Teams，团队会议与协作平台。",
    ),
    ("com.discord", "Discord，社区语音与文字聊天平台。"),
    ("com.tencent.xin", "微信，腾讯出品的即时通讯与社交应用。"),
    ("com.tencent.wechat", "微信，腾讯出品的即时通讯与社交应用。"),
    ("ru.keepcoder.telegram", "Telegram 即时通讯客户端。"),
    ("slack", "Slack，团队即时通讯与协作平台。"),
    ("zoom", "Zoom，视频会议与在线协作工具。"),
    ("microsoft teams", "Microsoft Teams，团队会议与协作平台。"),
    ("discord", "Discord，社区语音与文字聊天平台。"),
    ("wechat", "微信，腾讯出品的即时通讯与社交应用。"),
    ("微信", "微信，腾讯出品的即时通讯与社交应用。"),
    ("com.figma.desktop", "Figma，界面设计与原型协作工具。"),
    (
        "com.notion.desktop",
        "Notion，集笔记、知识库与项目管理于一体的工具。",
    ),
    (
        "md.obsidian",
        "Obsidian，基于本地 Markdown 文件的知识管理工具。",
    ),
    (
        "com.logseq.logseq",
        "Logseq，基于本地文件的大纲式知识管理工具。",
    ),
    ("figma", "Figma，界面设计与原型协作工具。"),
    ("notion", "Notion，集笔记、知识库与项目管理于一体的工具。"),
    (
        "obsidian",
        "Obsidian，基于本地 Markdown 文件的知识管理工具。",
    ),
    ("com.spotify.client", "Spotify，音乐流媒体播放服务。"),
    ("com.apple.music", "Apple Music，苹果的音乐播放与订阅服务。"),
    ("com.netflix.netflix", "Netflix 视频流媒体客户端。"),
    ("com.apple.finalcut", "Final Cut Pro，苹果的视频剪辑软件。"),
    (
        "com.adobe.photoshop",
        "Adobe Photoshop，图像编辑与处理软件。",
    ),
    (
        "com.adobe.illustrator",
        "Adobe Illustrator，矢量图形设计软件。",
    ),
    ("spotify", "Spotify，音乐流媒体播放服务。"),
    ("photoshop", "Adobe Photoshop，图像编辑与处理软件。"),
    ("final cut pro", "Final Cut Pro，苹果的视频剪辑软件。"),
    ("com.iterm2.iterm2", "iTerm2，功能增强的 macOS 终端模拟器。"),
    (
        "com.1password.1password",
        "1Password，密码管理与凭据同步工具。",
    ),
    ("com.bitwarden.desktop", "Bitwarden，开源密码管理器。"),
    ("iterm", "iTerm2，功能增强的 macOS 终端模拟器。"),
    ("1password", "1Password，密码管理与凭据同步工具。"),
    ("bitwarden", "Bitwarden，开源密码管理器。"),
    (
        "blackmagic disk speed test",
        "磁盘读写速度测试工具，用于评估硬盘性能。",
    ),
    (
        "com.apphousekitchen.aldente-pro",
        "AlDente，MacBook 电池养护工具，可限制充电上限、控制放电并监测电池健康。",
    ),
    (
        "aldente",
        "AlDente，MacBook 电池养护工具，可限制充电上限、控制放电并监测电池健康。",
    ),
    (
        "aidente",
        "AlDente，MacBook 电池养护工具，可限制充电上限、控制放电并监测电池健康。",
    ),
    (
        "com.amazon.quickwork.mac",
        "AWS 推出的 AI 工作助手桌面版，可连接本地文件、邮件与聊天工具，跨应用整理资料并执行任务。",
    ),
    (
        "amazon quick",
        "AWS 推出的 AI 工作助手桌面版，可连接本地文件、邮件与聊天工具，跨应用整理资料并执行任务。",
    ),
    (
        "com.zhipuai.autoclaw2",
        "智谱推出的本地 AI 智能体桌面应用（OpenClaw 一键安装包），支持接入 GLM 等模型并可通过飞书远程下达任务。",
    ),
    (
        "autoclaw",
        "智谱推出的本地 AI 智能体桌面应用（OpenClaw 一键安装包），支持接入 GLM 等模型并可通过飞书远程下达任务。",
    ),
    (
        "autoclaw2",
        "智谱推出的本地 AI 智能体桌面应用（OpenClaw 一键安装包），支持接入 GLM 等模型并可通过飞书远程下达任务。",
    ),
];

fn lookup_curated(key: &str) -> Option<&'static str> {
    CURATED.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}
