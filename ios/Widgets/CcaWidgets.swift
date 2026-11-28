import AppIntents
import SwiftUI
import WidgetKit

// 小组件（com.cca.remote.widgets）：主屏幕、锁屏上一眼看到各个账号现在怎样（Mac App 菜单栏面板的那一份）。只读 App 写好的那一份
// （ios/Glance 的 GlanceSnapshot，在和通知扩展共用的钥匙串分组里），不联网、拿不到配对的密钥。见 docs/dev/ios.md「小组件」

@main
struct CcaWidgets: WidgetBundle {
    var body: some Widget {
        AccountsWidget()
    }
}

/// 「账号额度」：一个工具（加小组件时选，默认 Claude）的账号，每个一行
struct AccountsWidget: Widget {
    var body: some WidgetConfiguration {
        AppIntentConfiguration(kind: "accounts", intent: GlanceConfig.self, provider: GlanceProvider()) { e in
            GlanceEntryView(entry: e)
        }
        .configurationDisplayName("账号额度")
        .description("配对的电脑上各个账号现在怎样：在用、空闲、额度用完，5 小时和本周用了多少。")
        .supportedFamilies([.systemSmall, .systemMedium, .systemLarge, .accessoryRectangular])
    }
}

struct GlanceEntryView: View {
    let entry: GlanceEntry
    @Environment(\.widgetFamily) private var family

    var body: some View {
        GlanceView(snapshot: entry.snapshot, tool: entry.tool, family: family, now: entry.date)
            .containerBackground(for: .widget) { Color(.systemBackground) }
            .widgetURL(GlanceLink.overview(entry.tool))
    }
}

struct GlanceEntry: TimelineEntry {
    let date: Date
    let snapshot: GlanceSnapshot?
    let tool: String
}

struct GlanceProvider: AppIntentTimelineProvider {
    func placeholder(in context: Context) -> GlanceEntry {
        GlanceEntry(date: Date(), snapshot: GlanceSample.snapshot(), tool: "claude")
    }

    /// 加小组件时的预览：还没有 App 写的那一份（没配对过、没打开过）时画说明用的那几个账号
    func snapshot(for configuration: GlanceConfig, in context: Context) async -> GlanceEntry {
        let s = GlanceStore.read()
        return GlanceEntry(date: Date(), snapshot: s ?? (context.isPreview ? GlanceSample.snapshot() : nil), tool: configuration.tool.rawValue)
    }

    func timeline(for configuration: GlanceConfig, in context: Context) async -> Timeline<GlanceEntry> {
        let s = GlanceStore.read()
        let tool = configuration.tool.rawValue
        let entries = GlanceTimeline.dates(s, tool: tool, from: Date()).map { GlanceEntry(date: $0, snapshot: s, tool: tool) }
        return Timeline(entries: entries, policy: .atEnd)
    }
}

/// 加小组件时选的：看哪个工具的账号（叫法和 App 的一样：GlanceText.toolName）
struct GlanceConfig: WidgetConfigurationIntent {
    static var title: LocalizedStringResource { "账号额度" }
    static var description: IntentDescription { IntentDescription("选显示哪个工具的账号。") }

    @Parameter(title: "工具", default: .claude)
    var tool: GlanceTool
}

enum GlanceTool: String, AppEnum {
    case claude, codex, agy

    static var typeDisplayRepresentation: TypeDisplayRepresentation { TypeDisplayRepresentation(name: "工具") }
    static var caseDisplayRepresentations: [GlanceTool: DisplayRepresentation] {
        [.claude: DisplayRepresentation(title: "Claude"), .codex: DisplayRepresentation(title: "ChatGPT"),
         .agy: DisplayRepresentation(title: "Antigravity")]
    }
}
