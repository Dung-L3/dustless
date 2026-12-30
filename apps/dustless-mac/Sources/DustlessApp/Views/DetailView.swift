import DustlessKit
import SwiftUI

struct DetailView: View {
    @ObservedObject var store: ScanStore
    let onClean: () -> Void

    @EnvironmentObject private var settings: AppSettings
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @State private var listOpacity = 1.0
    @State private var collapsed: Set<String> = []
    @State private var cursor: String?
    @FocusState private var listFocused: Bool
    @FocusState private var searchFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            if let message = store.busyMessage {
                busyBanner(message)
            }

            ScanPermissionNotice(store: store)
                .padding(.horizontal, Theme.Space.page)
                .padding(.top, Theme.Space.s)

            if let report = store.report {
                if let error = store.engineError {
                    staleBanner(error)
                }
                UnscannableNotice(report: report, showsDetail: true, identifier: "cleanup.unscannable")
                    .padding(.horizontal, Theme.Space.page)
                    .padding(.top, Theme.Space.s)
                tierContent(report)
            } else if let error = store.engineError {
                EngineErrorView(message: error, isBusy: store.isBusy) {
                    Task { await store.rescan() }
                }
            } else {
                EmptyStateView(isBusy: store.isBusy, scanLabel: scanLabel) {
                    Task { await store.rescan() }
                }
            }
        }
        .animation(reduceMotion ? nil : Motion.fade, value: store.busyMessage)
        .animation(Motion.gated(reduceMotion, Motion.fade), value: store.engineError == nil)
        .frame(maxHeight: .infinity)
    }

    private var scanLabel: String {
        store.report == nil ? settings.t("scanNow") : settings.t("rescan")
    }

    private func busyBanner(_ message: L10nText) -> some View {
        HStack(spacing: Theme.Space.s) {
            ScanActivityIcon(active: true)
            Text(settings.text(message))
                .font(Theme.Font.small)
                .foregroundStyle(Theme.Palette.textSecondary)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 7)
        .background(Theme.Palette.surface)
        .transition(.move(edge: .top).combined(with: .opacity))
    }

    private func staleBanner(_ error: L10nText) -> some View {
        HStack(alignment: .top, spacing: Theme.Space.s) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.subheadline)
                .foregroundStyle(Theme.Palette.warning)
            EngineErrorMessage(
                text: error,
                retry: { Task { await store.rescan() } },
                retryIdentifier: "cleanup.retry"
            )
            Button(action: { store.dismissEngineError() }) {
                Image(systemName: "xmark")
                    .font(.subheadline.weight(.bold))
            }
            .buttonStyle(.plain)
            .foregroundStyle(Theme.Palette.textMuted)
            .help(settings.t("close"))
            .accessibilityLabel(settings.t("close"))
            .accessibilityIdentifier("cleanup.error.dismiss")
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Theme.Space.page)
        .padding(.vertical, Theme.Space.s)
        .background(Theme.Palette.warningFill)
    }

    private func tierContent(_ report: ScanReport) -> some View {
        let allItems = store.tierTab.findings(in: report)
        let filteredItems = store.cleanupFilter.apply(allItems, lang: settings.language)
        let hiddenSelected = CleanupFilter.hiddenSelectedCount(selected: store.selectedFindings, visible: filteredItems)

        return VStack(spacing: 0) {
            HStack(spacing: Theme.Space.s) {
                TierPillBar(store: store)
                Spacer(minLength: Theme.Space.s)
                CleanupSizeMenu(store: store)
                searchField(firstItemId: CleanupItem.visible(RuleGroup.make(filteredItems), collapsed: collapsed).first?.id)
            }
            .padding(.horizontal, Theme.Space.page)
            .padding(.top, Theme.Space.s)

            if let skipped = report.ignoredCount, skipped > 0 {
                SkippedCaption(count: skipped)
                    .padding(.horizontal, Theme.Space.page)
                    .padding(.top, Theme.Space.s)
            }

            if let apply = store.lastApply, store.showingCleanupResult {
                CleanupResultCard(report: apply) { store.showingCleanupResult = false }
                    .padding(.horizontal, Theme.Space.page)
                    .padding(.top, Theme.Space.m)
                    .transition(.resultCard(reduceMotion))
            }

            HStack(spacing: Theme.Space.s) {
                Text(allItems.isEmpty
                     ? settings.tabEmpty(store.tierTab)
                     : sectionCount(shown: filteredItems.count, total: allItems.count))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.textMuted)
                Spacer(minLength: Theme.Space.s)
                if store.tierTab != .locked && !allItems.isEmpty {
                    Button(settings.t("selectAll")) {
                        store.selectAll(in: store.tierTab, filter: store.cleanupFilter, lang: settings.language)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(store.isBusy)
                    .accessibilityIdentifier("cleanup.selectAll")
                    Button(settings.t("selectNone")) {
                        store.selectNone(in: store.tierTab, filter: store.cleanupFilter, lang: settings.language)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(store.isBusy)
                    .accessibilityIdentifier("cleanup.selectNone")
                }
            }
            .padding(.horizontal, Theme.Space.page)
            .padding(.vertical, Theme.Space.s)

            listBody(filtered: filteredItems, all: allItems)
                .opacity(listOpacity)

            Divider().overlay(Theme.Palette.hairline)
            actionBar(hiddenSelected: hiddenSelected)
        }
        .background {
            Button("") { searchFocused = true }
                .keyboardShortcut("f", modifiers: .command)
                .opacity(0)
                .frame(width: 0, height: 0)
                .accessibilityHidden(true)
        }
        .animation(Motion.gated(reduceMotion, Motion.section), value: store.showingCleanupResult)
        .onChange(of: store.scannedAt) { _, _ in
            if !store.showingCleanupResult { fadeInFindings() }
        }
    }

    @ViewBuilder
    private func listBody(filtered: [Finding], all: [Finding]) -> some View {
        if all.isEmpty {
            TierEmptyView(tab: store.tierTab, isBusy: store.isBusy, scanLabel: scanLabel) {
                Task { await store.rescan() }
            }
        } else if filtered.isEmpty && store.cleanupFilter.isActive {
            CleanupNoResultsView { store.clearFilters() }
        } else {
            let groups = RuleGroup.make(filtered)
            let items = CleanupItem.visible(groups, collapsed: collapsed)
            ScrollViewReader { proxy in
                VStack(spacing: 0) {
                ScrollView {
                    LazyVStack(spacing: 2) {
                        if store.tierTab == .locked {
                            lockedHeader(count: filtered.count)
                        }
                        ForEach(Array(items.enumerated()), id: \.element.id) { index, item in
                            itemView(item)
                                .id(item.id)
                                .disabled(store.isBusy)
                                .staggeredAppear(index)
                                .transition(.cleanedRow(reduceMotion))
                        }
                    }
                    .padding(.horizontal, Theme.Space.page)
                    .padding(.vertical, Theme.Space.s)
                    .animation(Motion.gated(reduceMotion, Motion.section), value: store.scannedAt)
                }
                .scrollIndicators(.automatic)
                }
                .focusable(interactions: .edit)
                .focused($listFocused)
                .focusEffectDisabled()
                .simultaneousGesture(TapGesture().onEnded { listFocused = true })
                .onAppear { listFocused = true }
                .help(settings.t("listKeyboardHint"))
                .onKeyPress(.downArrow) { moveCursor(1, in: items, proxy: proxy) }
                .onKeyPress(.upArrow) { moveCursor(-1, in: items, proxy: proxy) }
                .onKeyPress(.space) { activateCursor(in: items) }
                .onKeyPress("/") { focusSearch() }
                .onKeyPress(.leftArrow) { setCursorGroup(expanded: false, in: items) }
                .onKeyPress(.rightArrow) { setCursorGroup(expanded: true, in: items) }
                .accessibilityIdentifier("cleanup.list")
            }
        }
    }

    @ViewBuilder
    private func itemView(_ item: CleanupItem) -> some View {
        switch item {
        case .group(let group):
            RuleGroupHeader(
                group: group,
                state: GroupSelection.of(group, selection: store.selection),
                isExpanded: !collapsed.contains(group.ruleId),
                isCursor: listFocused && cursor == item.id,
                onToggleSelection: { toggleGroup(group) },
                onToggleExpanded: { setExpanded(group.ruleId, collapsed.contains(group.ruleId)) }
            )
        case .finding(let finding, let nested):
            FindingRow(
                finding: finding,
                isSelected: store.selection.contains(finding.id),
                onToggle: { store.toggle(finding) },
                isCursor: listFocused && cursor == item.id,
                nested: nested,
                onSkip: { skip(finding) },
                skipError: store.skipFailures[finding.id],
                isSkipping: store.skipping.contains(finding.id)
            )
            .transition(.disclosure(reduceMotion))
        }
    }

    private func skip(_ finding: Finding) {
        let animation = Motion.gated(reduceMotion, Motion.section)
        Task { await store.skip(finding, animation: animation) }
    }

    private func toggleGroup(_ group: RuleGroup) {
        store.setGroup(group.findings, selected: GroupSelection.of(group, selection: store.selection) != .all)
    }

    private func setExpanded(_ ruleId: String, _ expanded: Bool) {
        withAnimation(Motion.gated(reduceMotion, Motion.section)) {
            if expanded {
                collapsed.remove(ruleId)
            } else {
                collapsed.insert(ruleId)
            }
        }
    }

    private func moveCursor(_ step: Int, in items: [CleanupItem], proxy: ScrollViewProxy) -> KeyPress.Result {
        guard !items.isEmpty else { return .ignored }
        let current = cursor.flatMap { id in items.firstIndex { $0.id == id } }
        let next = current.map { min(max($0 + step, 0), items.count - 1) } ?? (step > 0 ? 0 : items.count - 1)
        cursor = items[next].id
        withAnimation(Motion.gated(reduceMotion, Motion.micro)) {
            proxy.scrollTo(items[next].id)
        }
        return .handled
    }

    private func activateCursor(in items: [CleanupItem]) -> KeyPress.Result {
        guard !store.isBusy, let item = items.first(where: { $0.id == cursor }) else { return .ignored }
        switch item {
        case .group(let group): toggleGroup(group)
        case .finding(let finding, _): store.toggle(finding)
        }
        return .handled
    }

    private func setCursorGroup(expanded: Bool, in items: [CleanupItem]) -> KeyPress.Result {
        guard let item = items.first(where: { $0.id == cursor }) else { return .ignored }
        switch item {
        case .group(let group):
            setExpanded(group.ruleId, expanded)
        case .finding(let finding, let nested):
            guard nested, !expanded else { return .ignored }
            cursor = "group:\(finding.ruleId)"
            setExpanded(finding.ruleId, false)
        }
        return .handled
    }

    private func lockedHeader(count: Int) -> some View {
        HStack {
            Text(settings.t("lockedNeverDeleted"))
                .font(Theme.Font.caption)
                .foregroundStyle(Theme.Palette.textMuted)
            Spacer()
            Text("\(count)")
                .font(Theme.Font.number(size: 11))
                .foregroundStyle(Theme.Palette.textMuted)
        }
        .padding(.vertical, 6)
        .accessibilityIdentifier("cleanup.locked.header")
    }

    private func fadeInFindings() {
        guard !reduceMotion else {
            listOpacity = 1
            return
        }
        listOpacity = 0
        withAnimation(.easeOut(duration: 0.18)) { listOpacity = 1 }
    }

    private func searchField(firstItemId: String?) -> some View {
        SearchField(
            placeholder: settings.t("searchFindings"),
            text: $store.findingsQuery,
            identifier: "cleanup.search",
            focus: $searchFocused
        )
        .frame(minWidth: 140, maxWidth: 250)
        .onKeyPress(.escape) {
            store.findingsQuery = ""
            listFocused = true
            return .handled
        }
        .onKeyPress(.downArrow) {
            if let firstItemId { cursor = firstItemId }
            listFocused = true
            return .handled
        }
    }

    private func focusSearch() -> KeyPress.Result {
        searchFocused = true
        return .handled
    }

    private func sectionCount(shown: Int, total: Int) -> String {
        guard shown != total else { return settings.itemCount(total) }
        return settings.t("filterShowing", ["shown": "\(shown)", "total": "\(total)"])
    }

    private func actionBar(hiddenSelected: Int) -> some View {
        HStack(spacing: Theme.Space.m) {
            VStack(alignment: .leading, spacing: 2) {
                Text(store.selectedBytes > 0
                     ? settings.t("selectedLine", [
                         "count": settings.itemCount(store.selectedFindings.count),
                         "size": ByteFormat.string(store.selectedBytes),
                     ])
                     : settings.t("selectedNone"))
                    .font(Theme.Font.label)
                    .foregroundStyle(Theme.Palette.textPrimary)
                    .measuredChange(store.selectedBytes)
                    .accessibilityIdentifier("cleanup.selected")
                if store.selectedBytes > 0 {
                    Text(settings.t("willDelete"))
                        .font(Theme.Font.caption)
                        .foregroundStyle(Theme.Palette.textMuted)
                }
                if store.selectedLockedCount > 0 {
                    Text(settings.t("lockedExcluded", ["count": settings.lockedCount(store.selectedLockedCount)]))
                        .font(Theme.Font.caption)
                        .foregroundStyle(Theme.Palette.textMuted)
                }
                if hiddenSelected > 0 {
                    Text(settings.count(hiddenSelected, "filterHiddenOne", "filterHiddenMany"))
                        .font(Theme.Font.caption)
                        .foregroundStyle(Theme.Palette.warning)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("cleanup.filter.hidden")
                }
                if let change = store.selectionChange {
                    Text(settings.t("selectionChanged", [
                        "before": settings.itemCount(change.before),
                        "kept": settings.itemCount(change.kept),
                    ]))
                    .font(Theme.Font.caption)
                    .foregroundStyle(Theme.Palette.warning)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("cleanup.selectionChange")
                }
            }
            Spacer(minLength: Theme.Space.s)
            Button(settings.t("reviewAndDelete"), action: onClean)
                .buttonStyle(PrimaryButtonStyle())
                .disabled(!store.canClean)
                .keyboardShortcut(.return, modifiers: .command)
                .help(settings.t("reviewAndDeleteHelp"))
                .accessibilityHint(settings.t("safetyReadOnly"))
                .accessibilityIdentifier("cleanup.review")
        }
        .padding(.horizontal, Theme.Space.page)
        .padding(.vertical, Theme.Space.m)
        .background(Theme.Palette.surface)
    }
}

struct TierEmptyView: View {
    let tab: TierTab
    let isBusy: Bool
    let scanLabel: String
    let onScan: () -> Void

    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        VStack(spacing: Theme.Space.m) {
            Image(systemName: tab.symbolName)
                .font(.system(size: 28, weight: .light))
                .foregroundStyle(Theme.Palette.textMuted)
            Text(settings.tabEmpty(tab))
                .font(Theme.Font.body)
                .foregroundStyle(Theme.Palette.textSecondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 420)
            Button(scanLabel, action: onScan)
                .buttonStyle(SecondaryButtonStyle())
                .disabled(isBusy)
                .accessibilityIdentifier("cleanup.empty.scan")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("cleanup.empty")
    }
}

struct EmptyStateView: View {
    let isBusy: Bool
    let scanLabel: String
    let onScan: () -> Void

    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        VStack(spacing: Theme.Space.m) {
            Image(systemName: "internaldrive")
                .font(.system(size: 28, weight: .light))
                .foregroundStyle(Theme.Palette.textMuted)
            Text(settings.t("nothingScanned"))
                .font(Theme.Font.section)
                .foregroundStyle(Theme.Palette.textPrimary)
            Text(settings.t("emptyStateBody"))
                .font(Theme.Font.body)
                .foregroundStyle(Theme.Palette.textSecondary)
            Button(scanLabel, action: onScan)
                .buttonStyle(PrimaryButtonStyle())
                .disabled(isBusy)
                .accessibilityIdentifier("cleanup.emptyState.scan")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityElement(children: .contain)
    }
}

struct EngineErrorView: View {
    let message: L10nText
    let isBusy: Bool
    let onRetry: () -> Void

    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        VStack(spacing: Theme.Space.m) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 26, weight: .light))
                .foregroundStyle(Color(nsColor: .systemOrange))
            Text(settings.t("engineUnavailable"))
                .font(Theme.Font.section)
                .foregroundStyle(Theme.Palette.textPrimary)
            errorMessage
            Button(settings.t("retry"), action: onRetry)
                .buttonStyle(PrimaryButtonStyle())
                .disabled(isBusy)
                .accessibilityIdentifier("cleanup.retry")
            Text(settings.t("nothingDeleted"))
                .font(Theme.Font.caption)
                .foregroundStyle(Theme.Palette.textMuted)
        }
        .padding(Theme.Space.xxl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var errorMessage: some View {
        ScrollView {
            EngineErrorMessage(text: message)
                .frame(maxWidth: 520, alignment: .leading)
        }
        .frame(maxWidth: 520, maxHeight: 220)
    }
}
