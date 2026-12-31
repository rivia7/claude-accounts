---
paths:
  - "ios/App/Design.swift"
  - "ios/App/Views/Charts.swift"
  - "ios/App/Views/UsageStatsView.swift"
  - "ios/App/Views/CostStatsView.swift"
  - "ios/App/Views/CostSection.swift"
  - "ios/App/Views/UsageViews.swift"
  - "ios/App/Views/AccountDetailView.swift"
  - "ios/App/Views/Layouts.swift"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Page.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Charts.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/UsageStats.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/CostStats.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/CostSection.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/UsageViews.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/AccountDetail.kt"
  - "android/app/src/test/kotlin/com/cca/remote/CostChartTest.kt"
---

# 系统的字号调大以后（两个手机的成对修改）

用量统计、折合金额、账号页上的图。怎么换、为什么见 docs/dev/android.md「App」。平常的字号下两边都和以前一样，改了用截图比一比。Mac App 的字不跟系统的字号，没有这一套。

- 什么时候改成上下排：iOS 的 `RoomFor`、`StatsRoom`、`StatsColumns` 的 `fixed` / `text`（76、250）、`CostModelList` 里的 76、202 ↔ Android 同名的，数一样
- 字比平常大几倍（算宽度用）：iOS 的 `DynamicTypeSize.scale`（照字的大小；`@ScaledMetric` 照的是行高，只用来给字留高）↔ Android 的 `textScale`
- 上下排的样子：iOS 的 `StatsFigures`、`FigureList`（合计：几种排法的先后）、`AccountName(tall:)`、`CostRowFigures`、`CostDeviceLine`、`StatsHeaderLayers`、`CostModelList` 的金额一栏（72）↔ Android 同名的。iOS 的 `Layouts.swift` 和 Mac App 共用：改了 `ChipFlow` 两个 App 都编一遍，墓碑的截图也看
- 账号页的额度几块（iOS 的 `TileRows` 里的 66、210 ↔ Android 同名的）、「用量」右边什么时候查的（`UsageSection`）、名字下面的电脑和 Team（`AccountHeader`）：放不下时换行，不写省略号。iPhone 的字能到 3.6 倍（Android 最大 2 倍），多两种排法：电脑和 Team 写在头像下面（`place`）、「刷新用量」自己一行（`stacked`）
- 图下面的日期：iOS `CostChart` 的 `weekLabelStride`、`dayLabelStride`、`labelsFit`（34、39.5）、`dateWidth`、`datePlaces` ↔ Android 同名的；字没放大时 `dayLabelStride` 和 Mac 的一样（`phone-accounts.md`）。单元测试只有 Android 的（`CostChartTest` 的 `datesUnderTheBars`），iPhone 照它改
- 图多高：iOS 的 `ChartRoom`、`chartHeight` ↔ Android 同名的（150、128、104 三张）
- 截图：`ios/test.sh`、`android/box.sh` 的 `…bigtext…` ↔ docs/dev/ios.md、docs/dev/android.md 里列的那几张
