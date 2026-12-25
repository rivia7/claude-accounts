import SwiftUI

/// 能换着看两样的页（会话与评审、共享与同步、账号风控）的页头：标题，右边是现在这一样的操作（窗口窄、一行放不下时换到标题下面一行），一句说明；
/// 切换单独一行，换过去以后还在原处。只有一样能看时（views 是空的）没有切换
struct SwitchedPageHeader<V: Hashable, Controls: View>: View {
    let title: String
    let note: String
    /// 标题后面转不转圈；nil 是照 StatsPageTitle：在读 state 时转
    let busy: Bool?
    let views: [(V, String)]
    let selection: Binding<V>
    let controls: Controls

    init(_ title: String, note: String, busy: Bool? = nil, views: [(V, String)], selection: Binding<V>, @ViewBuilder controls: () -> Controls) {
        self.title = title
        self.note = note
        self.busy = busy
        self.views = views
        self.selection = selection
        self.controls = controls()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 10) {
                    StatsPageTitle(text: title, busy: busy)
                    Spacer(minLength: 8)
                    controls
                }
                VStack(alignment: .trailing, spacing: 10) {
                    StatsPageTitle(text: title, busy: busy)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    HStack(spacing: 10) { controls }
                }
            }
            Text(note)
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if !views.isEmpty {
                Picker("看哪一样", selection: selection) {
                    ForEach(views, id: \.0) { Text($0.1).tag($0.0) }
                }
                .toolPickerStyle()
                .labelsHidden()
                .fixedSize()
                .padding(.top, 10)
            }
        }
    }
}
