import DustlessKit
import SwiftUI

struct IgnoreSection: View {
    @ObservedObject var control: IgnoreControl

    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        Section {
            IgnoreContent(control: control)
        } header: {
            Text(settings.t("skippedTitle"))
                .accessibilityIdentifier("settings.ignore.title")
        } footer: {
            Text(settings.t("skippedNote"))
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("settings.ignore.footer")
        }
    }
}

struct IgnoreContent: View {
    @ObservedObject var control: IgnoreControl

    @EnvironmentObject private var settings: AppSettings

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s) {
            if !control.isLoaded {
                Text(settings.t("skippedLoading"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("settings.ignore.loading")
            } else if control.entries.isEmpty {
                Text(settings.t("skippedEmpty"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("settings.ignore.empty")
            } else if control.entries.count > Self.scrollThreshold {
                ScrollView { rows }
                    .frame(maxHeight: 240)
                    .accessibilityIdentifier("settings.ignore.list")
            } else {
                rows
                    .accessibilityIdentifier("settings.ignore.list")
            }

            if let error = control.error {
                Label(settings.text(error), systemImage: "exclamationmark.triangle.fill")
                    .font(.caption)
                    .foregroundStyle(.orange)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("settings.ignore.error")
            }
        }
    }

    private static let scrollThreshold = 4

    private var rows: some View {
        VStack(spacing: 0) {
            ForEach(Array(control.entries.enumerated()), id: \.element.id) { index, entry in
                if index > 0 { Divider() }
                row(entry)
            }
        }
    }

    private func row(_ entry: IgnoreEntry) -> some View {
        let title = RuleText.description(ruleId: entry.ruleId, engineDescription: entry.desc ?? "", lang: settings.language)
        return HStack(spacing: Theme.Space.m) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .lineLimit(1)
                    .truncationMode(.middle)
                PathText(path: entry.path, font: .caption.monospaced())
            }
            Spacer(minLength: Theme.Space.s)
            Button(settings.t("skippedRemove")) {
                Task { await control.remove(entry) }
            }
            .disabled(control.removing != nil)
            .help(settings.t("skippedRemoveHelp"))
            .accessibilityLabel("\(settings.t("skippedRemove")): \(title)")
            .accessibilityIdentifier("settings.ignore.remove.\(entry.ruleId).\(entry.path)")
        }
        .padding(.vertical, 6)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("settings.ignore.row.\(entry.ruleId).\(entry.path)")
    }
}
