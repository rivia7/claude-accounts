---
paths:
  - "ios/App/Design.swift"
  - "ios/App/Views/*.swift"
  - "ios/Glance/*.swift"
  - "android/app/src/main/kotlin/com/cca/remote/ui/*.kt"
  - "android/app/src/main/kotlin/com/cca/remote/widget/GlanceViews.kt"
  - "android/app/src/test/kotlin/com/cca/remote/CostChartTest.kt"
---

# 系统的字号调大以后（两个手机的成对修改）

各页、小组件上的字，放不下时换一种排法，不写成「…」、不从词中间断开、不比屏幕宽。iPhone 的字能到 3 倍多（「辅助功能」里那五档），Android 最大 2 倍。怎么换、为什么见 docs/dev/android.md「App」。平常的字号下两边都和以前一样，改了用截图比一比。Mac App 的字不跟系统的字号，没有这一套。

- **新加、改一行时**：不直接写 `lineLimit(1)` / `maxLines = 1`、写死的高，用两边同名的这几样（iOS 在 `Design.swift`，Android 在 `Page.kt`），Android 照 iPhone 同一处用同一样：
  - `oneLine`、`twoLines`、`lines(平常, big:)`：平常一行、两行，字大了最多几行（iPhone 到了「辅助功能」的几档再多一倍）
  - `TagLine`：名字和后面的标签，放不下的换到下一行；`SideOrBelow`：右边的按钮、数，放不下时写到下面；`RoomFor(fixed, text)`：一页里的几行一起改成上下排
  - 只有 iPhone 有的（字更大）：`cappedSize()`（旁边的小图标、固定在屏幕底下的那一块）、`HeadIcon`（列表小标题前面的图标：那里拿到的是放大好的字号，`cappedSize()` 收不小；列表的行里也是，图标自己写上 `.font(.body)`）、开关的 `.toggleStyle(.roomy)`、挑中的勾 `PickMark`、最大的三档让目录在「/」后面断开的 `Texts.wholeDir`、`ownWidth()`（`ViewThatFits` 里「一行放得下」的排法，各样都带上：不带的，后面空着也可能写成「M…」；Android 的 `Row` 先排的先拿够，不用）。只有 Android 有的：`middleCut()`（从中间省略只在一行时有）、`SwitchLabel`、`fewWords()`、`BelowIfTight`、`SegmentsFit`（铺满一行的分段按钮；iPhone 的分段按钮不跟字号）
  - Android 上外面先问它多高的（`IntrinsicSize` 的那几行卡片、分栏的 `PaneColumn`）：里面不用 `TagLine`、`SideOrBelow`（`FlowRow` 折成两行也只答一行的高），用 `BelowIfTight`；自己写的排法另外答多高，加进 `RowHeightTest`
  - 字在屏幕正中间的整页（配对、打开共享链接的几步）放进 `Centered`（`PairSheet.swift` ↔ `Pair.kt`）：放不下时能滚；不能滚的，字只好省略
- **`RoomFor` 的数**（iOS ↔ Android 一样；写了两个的是 Android 把页边也算在里面）：总览顶上那一句和按 Team 的筛选 50 / 210，紧凑的一行 98 / 165，`CostModelList` 76 / 202，统计两页的 `StatsColumns` 76 / 250，会话用量 82 / 190，账号页的额度 `TileRows` 66 / 210，墓碑的一行 80 / 200，配对过的电脑 58 ↔ 76 / 190，评审导图 46 ↔ 74 / 230、56 ↔ 80 / 200、28 / 155
- 字比平常大几倍（算宽度用）：iOS 的 `DynamicTypeSize.scale`（照字的大小；`@ScaledMetric` 照的是行高，只用来给字留高）↔ Android 的 `textScale`
- 用量统计、折合金额：iOS 的 `StatsFigures`、`FigureList`（合计：几种排法的先后）、`AccountName(tall:)`、`CostRowFigures`、`CostDeviceLine`、`StatsHeaderLayers`、`CostModelList` 的金额一栏（72）↔ Android 同名的。iOS 的 `Layouts.swift` 和 Mac App 共用：改了 `ChipFlow` 两个 App 都编一遍，墓碑的截图也看
- 账号页：「用量」右边什么时候查的（`UsageSection`）、名字下面的电脑和 Team（`AccountHeader`）放不下时换行。iPhone 多两种排法：电脑和 Team 写在头像下面（`place`）、「刷新用量」自己一行（`stacked`）；额度那几个大数字照 `@ScaledMetric` 放大
- 墓碑「分组对比」的卡片多宽才放两张，照字的大小放宽：iOS 的 `EvenGrid(minWidth:)` ↔ Android 的 `cemeteryColumns`。卡片里名字和个数写不写一行的那个宽（`CemeteryGroupCard.wide` ↔ `CARD_WIDE`）不跟字号，都是 300：字大了一行放不下，自己就上下排
- 教程、更新说明底下的按钮：iOS `Guide.swift` ↔ Android `Guide.kt` 的 `CardButtons`；终端上面、下面那两排（`ReviewStrip`、`TerminalStatusBar` ↔ `ReviewStrip`、`StatusBar`）：放不下时字一行、按钮一行
- 图下面的日期：iOS `CostChart` 的 `weekLabelStride`、`dayLabelStride`、`labelsFit`（34、39.5）、`dateWidth`、`datePlaces` ↔ Android 同名的；字没放大时 `dayLabelStride` 和 Mac 的一样（`phone-accounts.md`）。单元测试只有 Android 的（`CostChartTest` 的 `datesUnderTheBars`），iPhone 照它改。图多高：iOS 的 `ChartRoom`、`chartHeight` ↔ Android 同名的（150、128、104 三张）
- 小组件（多大是定死的）：字最多跟到哪（iOS `GlanceView` 的 `dynamicTypeSize(...)`：大的到「辅助功能」第一档，别的到它前面一档 ↔ Android 的 `SCALE_TALL`、`SCALE_MAX`）；放不下时先不画小条、写短的那一句、折成两行，再少放账号（iOS 的 `fitting`、`ViewThatFits` ↔ Android 的 `Look`：先用 `Paint` 量好，**量的和画的要是同一种排法**）；短的那一句 iOS 的 `brief` ↔ Android 的 `GlanceText.USED_UP`；模型名那一栏 40、放大以后 64。iOS 上高度定死的 `VStack`（小组件；总览的卡片一排一样高，也是）竖着平分着给：每一行带 `.fixedSize(horizontal: false, vertical: true)`（不带的，能缩小的字照那么矮缩），靠底的用 `frame(maxHeight:)`、不用 `Spacer`（前后各多算一段空，放得下的也不写了）
- 截图：`ios/test.sh`、`android/box.sh` 的 `…bigtext…` ↔ docs/dev/ios.md、docs/dev/android.md 里列的那几张
