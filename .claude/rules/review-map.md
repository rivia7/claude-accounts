---
paths:
  - "cli/src/cmd/review/log.rs"
  - "cli/src/cmd/topic.rs"
  - "cli/src/cmd/cost/sessions.rs"
  - "cli/src/cmd/remote/status.rs"
  - "macos/Sources/CcaKit/Protocol/Reviewer.swift"
  - "macos/Sources/CcaKit/Model/ReviewTexts.swift"
  - "macos/Sources/CcaApp/Review.swift"
  - "macos/Sources/CcaApp/CostSessions.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Review.swift"
  - "ios/App/ReviewTexts.swift"
  - "ios/App/Views/ReviewMap.swift"
  - "ios/App/Views/CostSessions.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Review.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ReviewMap.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ReviewTexts.kt"
---

# 会话与评审那一页的成对修改

「会话与评审」（Mac 侧栏、手机折合金额页里的一页）：「用量」里每个会话的内容简介，「评审导图」，手机上选评审的账号和模型。怎么实现、怎么测见 docs/dev/cost.md「每个会话的用量」、docs/dev/review.md「记录和评审导图」；
用量本身在 `cost.md`，评审怎么跑在 `review.md`。

- 内容简介（`topic.rs`，统计折合金额时查一次，写进 `session-usage.json` 的 `n`，不改 `COST_BUILD`）：Claude Code 记录末尾的 `custom-title`、`ai-title`、`last-prompt`，Codex 的 `threads`（`codex.rs`，同 `topic.md` 的通知），agy 的 `annotations`、`conversation_summaries.db`（`agy.rs` 的 `resolve_topic`）↔ `tests/cost_view.rs` 的 `session_topics`；
  清理照 `local.rs` 的 `topic_text` ↔ PROTOCOL 2.2 的 `cost_sessions[].topic` ↔ Swift 的 `CostSession.topic`、`costSessionTitle` ↔ `cost/table.rs` 的「内容」一列
- 评审的记录 `~/.cca/review/log/<会话的 id>.json`（`log.rs` 的 `note`：`serve.rs` 每次评完写）↔ Mac 的 `CcaWatcher` ↔ PROTOCOL 1 的刷新清单；不放意见的内容
- 给界面的：`log.rs` 的 `map`（`reviews`）、`Links::mark`（`cost_sessions[]` 的 `reviewed`、`review_of`）、`Outcome::word`（`ok`、`found`、`suspect`、`failed`）↔ PROTOCOL 2.2 ↔ Swift 的 `ReviewedSession`、`CostSessionReviewed`、`CostSessionReviewOf`、`ReviewResult` ↔
  夹具 `state.json`、`Generic.swift` 的 `reviewsInvariants`、`costSessionInvariants`、回归 10g；评审自己的对话照它报的会话 id 认（Codex 的 `thread`、agy 的 ACP 会话）
- 说法：一次的结果 `log.rs` 的 `outcome_text`（`cca reviewer log`）↔ Mac 的 `ReviewTexts.swift` ↔ iPhone、Android 的 `ReviewTexts`（一字不差）；颜色只表达结果：没问题绿、待核实黄、有问题红、没评成灰（Mac `Review.swift` ↔ iOS `Design.swift` ↔ Android `Marks.kt`）；
  「会话与评审」「用量」「评审导图」三个叫法几端一样
- 给手机的（`cli/src/cmd/remote/status.rs`）：会话第 12、13 项（`topic_phone`、`sess_review`）、`reviews`（`reviews_of`、`reviews_doc`；几个上限 `REVIEWS_PHONE*`；太长时在两份会话用量之后去掉）、`reviewer`（`reviewer_of`：`model`、`effort`、`fast`、`default`、`choices`）、`reviewers`（三种工具的会话各一份，同 `reviewer`；`reviews` 那一行第 7 项是会话的工具，Claude Code 的不写；两种行最后的「续接」在 `resume.md`）、`review_launch`（见 `review-launch.md`）↔ docs/dev/remote.md「手机上的账号」↔
  CcaRemoteKit `Review.swift` 的 `HostReview`、`SessionReviewed`、`HostReviewerKnobs`，`HostSession` 的 `topic`、`reviewed`、`reviewOf`，`Status.swift` 的 `HostToolReviewer`、`HostStatus.reviewers`、`reviewerBlocks`（旧版的 cca 只给 `reviewer`：当成 Claude Code 的会话那一份） ↔ `android/kit` 同名的 ↔ 两份 ccaguest 的 `reviewerJSON`、`knobsJSON`、`reviewedJSON` ↔ `tests/kit/phone.rs`、两份 KitTests ↔ 两份 Demo 的 `reviewerDoc`、演示的会话和导图
- 手机上换：MANAGE 的 `reviewer`（`on`、`a`，`m`、`e`、`f`，`t`：评哪种工具的会话，只在有 `reviewers` 时给）：`ops.rs` 的 `Op::Reviewer` ↔ server/README.md「启动器」↔ `ManageOp.reviewer`、`reviewerKnob`（没有 `choices` 的是旧版的 cca，不给）↔ 两份 ccaguest 的 `manage … reviewer` ↔ `kit/relay.rs` 的 `MANAGE_CCA`（照写 cca 说的那句）↔ `tests/remote_launch.rs`
- 页面：Mac 的 `SessionsView`（`usage`、`map`）↔ iPhone、Android 的 `SessionsMode`（设置里的键 `sessionsMode`）；iOS `Views/ReviewMap.swift` ↔ Android `ui/ReviewMap.kt`（`initial`、`latest`、`sessionLine`、卡片、图例、顶上的「更换」）；`Pages` 的 `reviews`、`reviewsOffered`、`reviewsInUse`、`reviewerHosts` 两边同名；
  顶上每种工具一行（iOS 那一栏的 `lines` ↔ Android `ReviewMap.reviewerLines`）；「⋯」里的「并行评审」：iOS `Views/ReviewMap.swift` 的 `ReviewerMenu`、`ReviewerOptions` ↔ Android `ui/ReviewMap.kt` 同名的
  （三种工具的会话各一行，点进去才是账号、模型：Android 的 `ReviewerAt(tool, page)`）；「并行评审怎么用」（`ReviewGuide`，字见 `review-tools.md`）点开着没有：iOS、Android 的 `reviewGuideOpen`
  （键 `reviewGuide`）↔ Mac 的同名一个（键 `review.guide`）；提示卡片 `review-map`；截图：`-screen review-map|review-guide` ↔ `--es screen review-map|review-guide`，Mac 的场景 `review-map`、`review-map-guide`
