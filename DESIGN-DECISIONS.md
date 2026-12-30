# Design decisions

## 1. Native motion, not GSAP

Dustless is a native SwiftUI/AppKit macOS app. There is no React, DOM, SVG document, or WebView surface for GSAP to animate. GSAP cannot drive `NSWindow`, `NSView` or SwiftUI transitions directly, and moving the app into a WebView to use it would be a product rewrite with no user benefit. The motion system is built on SwiftUI `Animation`, `withAnimation`, `transition`, `matchedGeometryEffect`, `contentTransition`, and `TimelineView` only where a value needs deliberate interpolation. `Motion.swift` owns the duration/curve tokens and the Reduce Motion gate.

## 2. Applications is a top-level module

Application removal was buried under Storage → Advanced → Applications. The owner's job is application management, not a cache sub-feature. It becomes `Applications` in the sidebar with a direct row action, search, sort, running state and related-data totals. Storage keeps volumes and large files.

## 3. Tier selection moves to Cleanup

Safe / Review / Locked are context for the Cleanup screen, not global navigation. Sidebar tiers added badges and rows that duplicated the module. They move into a pill selector at the top of Cleanup. The sidebar keeps only jobs.

## 4. Uninstall defaults to Trash

The uninstaller keeps the existing engine safety gates: only `.app` bundles under `/Applications` or `~/Applications`, a safe bundle identifier, canonical paths, no system apps, no user documents. Related data is the engine's own bundle-id templates only. The default action moves everything to the Trash; permanent delete remains an explicit second choice inside the same confirmation sheet. Cancel runs nothing.

## 5. Related data is named, sized and optional

The engine reports related paths with a kind and measured size. The confirmation shows the app bundle, support, cache, preferences, logs, saved state, containers and other related items. Unknown or user-created data is not offered. A single checkbox controls related data; the app bundle is always included in the uninstall.

## 6. Memory group actions are graceful

A group represents one application, so its direct action is "Quit app" (`NSRunningApplication.terminate()`), not a file delete. Per-process Stop and Force Stop stay in the expanded group, where the target is explicit. A running app is never force-killed as part of an uninstall; if it does not quit, the uninstall is refused with the reason.

## 7. Values do not count up

The previous count-up animation briefly disagreed with the engine number. The hero value is the measured value from the first frame. A selection or refresh may acknowledge the change with a short opacity/scale transition, but a byte count is never animated through invented intermediate numbers.

## 8. One primary action per screen

The primary action lives in the page header or the pinned footer. Row actions are secondary. A screen never presents two filled buttons with the same weight.

## 9. Stagger is capped

List entrance uses at most eight items with a 24 ms stagger; later rows appear together. Filtering does not replay the entrance. This keeps large process and app lists responsive.

## 10. Sidebar width and grouping

Sidebar width is 232 pt. Workspace contains Overview, Cleanup, Storage and Applications; System contains Memory and Network. This is the maximum grouping that stays readable at the 940 pt minimum window width.

## 11. Uninstall has two named scopes

The default is **Remove application** and keeps every related item. **Remove application & selected data** reveals a per-item checklist; unchecked paths never reach the engine. A result that leaves related data is titled **Application removed**, not **Uninstalled**. A partial result keeps the remaining paths and offers a retry that runs against the original bundle identity only after the engine revalidates its templates and canonical paths. This preserves the safety default while making the scope visible.

## 12. Permission waiting is not a fake state

macOS does not expose whether a TCC prompt is visible to the app. After five seconds the scan shows **Waiting for access**, explicitly saying the system *may* be asking. A completed report with denied reads shows **Some folders could not be read** and links to Files & Folders. Dustless never claims that permission was granted, and never reports a complete scan when protected data could not be read.

## 13. Process actions state what they can prove

A protected process has no Stop/Force Stop control. A Stop result means the signal was accepted, not that the process exited; the list refresh is the proof. A Quit result is only success after the exact bundle-path instances disappear; a still-open app shows a warning instead of a checkmark. Force Stop remains a secondary, explicitly labelled action.

## 14. On/off is a switch, not a button

The AirDrop (AWDL) control in the Network panel and the menu bar popover is a switch, because it changes a persistent state rather than running a command once. The switch is 36×20 pt with a 16 pt knob, uses the accent for on and the hairline tone for off, and keeps the same Toggle accessibility role and identifiers as before. The new "Follow the power source" row uses the same switch and states the rule (battery: off, power: on) instead of claiming a result the app has not measured. One-time permission actions stay buttons: they are setup, not state.

## 15. VM mode is one switch in the popover and Settings

The VM mode control is the same 36×20 `DustlessSwitch` in the menu bar popover and the same `Toggle` with the switch style in Settings, because it changes a persistent host state rather than running a one-shot command. The row appears only on a Mac with a battery: Low Power Mode has no meaning on a desktop. Its caption reports the measured facts — the current power source and whether Low Power Mode on battery is on, off or unreadable — instead of restating the switch label. Turning it on without the scoped power permission raises the one-time setup dialog; the permission itself stays a button in Settings. The switch never starts or stops the VM, and Reduce Motion removes the knob spring through `DustlessSwitchTrack`. The popover keeps one primary action per screen (decision 8) by making this row a plain switch row with no filled button.

## 16. Pow for one-shot effects, behind Reduce Motion

The owner asked for a livelier interface. SwiftUI covers most of it: module switches slide up 10 pt and settle from 98.5 % scale (`moduleEnter`), checkboxes swap their symbol with `.symbolEffect(.replace)` and bounce once, byte values change with `contentTransition(.numericText())` from the old measured value to the new one, the scan indicator is an SF Symbol with an iterative variable-colour effect while the engine is actually working (it replaces the spinner, so it is an activity indicator, not ambient decoration), and the menu bar module tiles bounce their icon and lift 3 % on hover. Three effects are not native and come from Pow (EmergeTools, MIT, issue #154), used only in `DustlessApp`: the cleanup result card pops in (`.movingParts.pop`), its deleted total sprays accent sparkles once when bytes were deleted (`changeEffect(.spray)`), and rows removed by a cleanup vanish (`.movingParts.vanish`). Pow does not read Reduce Motion, so every call is gated in `MotionEffects.swift`; under Reduce Motion each becomes an opacity change or nothing. Decision 7 still holds: nothing counts through invented numbers. Nothing loops except the scan indicator, and only while a scan or delete runs.

## 17. Cleanup groups findings by rule

A rule with several findings (four `node_modules`, three Gradle versions) shows one header row: a tri-state checkbox (none, `minus.circle.fill` for some, all; a lock when nothing in it is deletable), a chevron, the tier badge, the rule description, an item-count capsule and the group total. The header checkbox selects or clears only the deletable findings of the group. Groups start expanded so every finding is still one click away and every existing row identifier stays reachable; collapsing animates the chevron and the rows (`disclosure` transition) and is remembered while the screen is open. A rule with a single finding is not wrapped in a group. Filtering regroups without animation (DESIGN.md: a filtering list does not animate each pass). The render suite draws a `cleanup-groups` screen and the layout test requires the same rows in every language.

## 18. The popover is a launcher, not a menu

Six module rows with key equivalents took about a third of the popover. They are now a 3 × 2 grid of tiles (icon and title, shortcut in the help tag, selected-count badge on Cleanup), with the same `menubar.module.*` identifiers. Rescan is a 34 pt round button beside the primary action instead of a second full-width button, so the popover keeps one filled action (decision 8).

## 19. The Cleanup list is keyboard-driven

The list takes focus; Up and Down move a visible cursor (a 1.5 pt accent ring, not colour alone: it is an outline), Space toggles the finding or the whole group under it, Left collapses the group (from a nested row it jumps to its header), Right expands it, and the list scrolls to keep the cursor visible. The hint is the list's help tag. ⌘↩ still opens the review. Two macOS details make this work and must not be undone: the focus and the key handlers sit on a container around the `ScrollView`, not on the `ScrollView` itself, because `NSScrollView` consumes arrows and Space for scrolling before `onKeyPress` runs; and the container uses `.focusable(interactions: .edit)`, because plain `.focusable()` only takes focus when the system Keyboard navigation setting is on. The list takes focus when it appears and again when clicked. The UI test `the cleanup list moves and selects from the keyboard` drives the real app; it also fixed the AX driver, which posted every key twice (HID tap and the process) and re-activated the app before each key, so a key test could never pass reliably before.

## 20. Always skip lives on the row, and its undo lives in Settings

"Always skip this item" is a per-row action, so it sits on the row: a quiet "…" menu at the trailing edge and the same entry in the right-click menu, never a filled button (decision 8) and never a checkbox state, because skipping is not a selection. It needs no confirmation and no toast: it deletes nothing and is undone from Settings, and the item's help text says so. After the engine confirms, the row leaves with the same vanish used for cleaned rows (opacity under Reduce Motion), and the totals change by exactly what the engine would report. If the engine refuses, the row stays and its own warning line quotes the engine's message; there is no success state to fake. A count above zero adds one muted line under the tier tabs, "3 items skipped by your list", with a Manage link that opens Settings; a count of zero or unknown draws nothing. Settings gains a "Skipped items" section: each entry shows the rule's description and the path, middle-truncated, with a Remove button; a list longer than four rows scrolls inside the section so the Settings window does not grow with it; the empty state says where to create an entry. Removing an entry makes the main window rescan, so the item comes back without a manual refresh. The render suite draws the Settings section with and without entries, and a Cleanup strip with the caption and a failed skip, in all three languages; the Cleanup strip and the empty Settings screen are in the fixed-geometry check.

## 21. Unavailable simulators are a card and a sheet in Cleanup, not a rule

Simulators whose runtime is gone are not findings: they cannot be selected, cannot be partly deleted, and `simctl` decides what goes. So they get one compact card between the Cleanup summary and the tier pills (`Unavailable simulators: N · X`), one review sheet and one result view. The card is hidden when there are none, shows `—` while the list is being read, and shows a muted one-line note for `unsupported` and `unavailable` (a Mac without Xcode is not an error, and the note never asks for anything) and a warning row with Retry for a real failure. A total with an unmeasured device is prefixed with `≥` rather than shown as exact. It reads when Cleanup opens and again after every scan, in the engine, never on a timer. The review sheet follows `ConfirmDeleteSheet`: yellow tier badge, the plain consequence (the apps, documents and saved state inside each device go too, and it cannot be undone), one row per device with name, runtime read as `iOS 16.0` and UDID, the measured size or `—`, a total, Cancel on Escape, and the system-red `DestructiveButton` with no default action and no Return shortcut. The result replaces the sheet content without a transition (one sparkle on the freed figure only if bytes were freed, none under Reduce Motion) and lists every device as deleted, still present or failed; a device that is still there is never shown as removed, and its size is `—` because nothing was freed. A refusal because Simulator is running, or because that could not be checked, is its own title (`Nothing was deleted`) with the reason in plain words and the preview kept, so the user quits Simulator and reviews again. The render suite draws the card, the unsupported/unavailable/failed/measuring states, the sheet, a mixed result and the refusal in vi, en and zh; the card is also in the fixed-geometry check, the sheets are not because `ImageRenderer` cannot draw their scroll views (entry 193).


## 24. Cleanup has one filter, and it never changes what is deleted

The Cleanup header carries the tier pills, a size menu (any, ≥ 100 MB, ≥ 1 GB) and the search field. The tier pill is the tier filter: one tier at a time, with its count, as in decision 3; the size menu and the search compose with it. Search ignores case and diacritics and looks at the path, the rule id and the rule description in the language on screen. `/` or ⌘F focuses the search from the list; Esc clears it and returns to the list; ↓ moves to the first row. Group headers and the keyboard cursor (decision 19) work on the visible findings, and Select all and Select none touch only what is visible. Deleting does not: the confirmation lists every selected finding, and when some selected findings are not on screen the footer says so in the warning colour ("2 selected items are hidden by the filter"). When nothing matches, the list is replaced by one sentence and a **Clear filters** button. Filtering does not animate the list (decision 17).

## 25. Undo is offered only where the Trash can honour it

A move to the Trash (Applications uninstall, Large files) shows an **Undo** button on the result card for 15 seconds and then removes it; there is no countdown and nothing loops (decision 7), and under Reduce Motion it disappears without a fade. Undo reports each item as restored, skipped with a reason (something already at the original path, no longer in the Trash, original folder gone) or failed with the system's message; it never overwrites. Cleanup's direct delete has no Undo and the result says the items were deleted permanently and cannot be undone; a permanent uninstall says the same for its count. The offer ends when the card is closed.

## 22. First-run introduction is three pages and ends in one click

A sheet on the main window, once, then only on request (Settings → About, Help menu). Page 1 says what Dustless does and that nothing is deleted without confirmation; page 2 shows the real `TierBadge` for green, yellow and red with the same facts as the README (green deleted directly after the summary is confirmed, yellow reviewed item by item, red never deleted); page 3 reports Full Disk Access as the last scan measured it and says scanning works without it. The status never claims access was granted (decision 12): before a scan it reads "Not checked yet", and a clean scan says it proves nothing about the setting. Back, Next and Get started sit on the right, Skip on the left, page dots in the middle with a "Page n of 3" label. Return is the primary action and Esc skips; both mark the introduction as seen. Pages push sideways, and under Reduce Motion they swap without animation. The Open button is secondary so the sheet keeps one filled action per page (decision 8).

## 23. The startup-disk bar splits reclaimable space by tier

Overview shows one horizontal bar of the startup volume: used by others, reclaimable green, reclaimable yellow, free. Tier is the split because it is the only category the scan data carries at a useful level: rule ids name single tools, so a prefix grouping would be an invented taxonomy. Colours are the tier tints from `TierBadge`, a muted neutral for others and the hover tone for free, and every swatch has a text label and a byte value in the legend, so nothing is colour-only. Before a scan the reclaimable segment is absent and its legend entry reads `—`. A scan older than a minute gets a caption with its age. A tiny reclaimable value keeps a minimum visible width while the legend keeps the true bytes, and a full or unreadable volume draws only what was measured. The bar and legend are one VoiceOver element reading every label and value. Widths animate on change, gated on Reduce Motion; the track itself never resizes, so this is not the entrance-by-width DESIGN.md rules out. The legend wraps into an adaptive grid, so the card holds at the narrowest window.

## 26. Low free space is a strip in the popover and a badge on the icon

When the startup volume has less free space than the user's threshold, the popover gets one strip above its header: a warning triangle, "Only 8.4 GB free on Macintosh HD", and a secondary (not filled) "Review cleanup" button, so decision 8 and the launcher shape of decision 18 still hold: the popover keeps one filled action. The button only opens the main window on Cleanup; it never starts a scan, and the strip names no cleanable amount because nothing was scanned. The menu bar icon switches to the same leaf with a knocked-out exclamation badge in its lower right corner, still a template image, so the state is carried by shape and survives the monochrome menu bar and Increase Contrast; its accessibility label states the free space. A measurement older than the 15-minute check interval (the disk could not be read since) keeps the warning but adds "Measured 40 min ago" under the message, instead of presenting an old number as current. The strip fades in over 0.16 s through `PanelMotion`, and with Reduce Motion it appears without animation; nothing loops. The threshold (Off, 10, 20 default, 50 GB) is one picker in Settings under Storage. The render suite draws `menubar-low-disk`, `menubar-icon` (both icon states, enlarged) and the Settings row in all three languages.

## 27. Full Disk Access is shown as measured, with three honest states

The onboarding access page and the unreadable-folders notice state what macOS answered when Dustless tried to open a protected file: "Full Disk Access is on" (check mark), "Full Disk Access is off" (warning triangle), or "Cannot tell if Full Disk Access is on" (question mark, with a line saying no protected file was found to test). Unknown is never drawn as on. The page keeps its single secondary button, "Open Full Disk Access Settings". In the notice, the probe result is one extra line under the body; when it is off the notice's settings button changes to the Full Disk Access pane, otherwise it keeps its Files & Folders target. The scan's count of unreadable rules stays as a second line on the onboarding card only when it is above zero. The result is re-read on launch, when the app becomes active and after each scan, so returning from System Settings updates the page without a rescan. The render suite draws `onboarding-3-fda-granted|denied|unknown` and `permission-fda-granted|denied|unknown` in all three languages.

## 28. Navigation puts cleanup first and the other modules under Tools

The sidebar has two groups: Workspace (Overview, Cleanup, Storage), the disk-cleanup core, and Tools (Applications, Memory, Network) below it, so a new user reads the app as a cleaner with extras. Overview keeps its single filled button, which already leads to cleanup (Scan before a scan, then Clean safely, Review, or Pick what to clean), and loses the Cleanup and Storage shortcut tiles, which duplicated the button and the sidebar; the module row now carries the Tools title and only Applications and Memory. The Go menu keeps every item, title and shortcut (⌘1 to ⌘6), and the popover already puts the cleanup actions directly under the status card, before the module shortcuts, so it is unchanged. No feature was removed.

## 29. On-screen explanations are one short sentence; detail lives in help or is dropped when it only repeated the action

Everyday users read one line and press a button, so long cautious paragraphs were cut to one sentence of about 90 characters or less in English, in vi, en and zh together, with no key renamed. Detail that a tooltip already carried stays there (low-disk review, clean-safely, memory pressure, skipped note); no new chrome was added. Nothing the product promises was weakened: "red is never deleted", what the Trash keeps until emptied, the permanent-delete warning, the Full Disk Access caveat (scanning works without it, unreadable folders are listed and never guessed, a clean scan does not prove the setting is on), the admin-password rules and the age of stale data are all still stated, only shorter. What was removed repeated the button or the title ("Select each item you want to delete" above a list of checkboxes) or gave examples.

| Where | Before | After |
|---|---|---|
| Onboarding welcome | Dustless finds caches and build output that your tools can rebuild, shows what it found and how big it is, and lets you free that space. | Dustless finds caches your tools can rebuild and helps you free that space. |
| Onboarding safety | It never deletes anything without your confirmation. Cancelling leaves everything untouched. | Nothing is deleted without your confirmation. |
| Onboarding yellow tier | Regenerable, but may still be in use or hold work, such as VM disks, emulator images or build output. You review each item first. | Rebuildable, but may be in use or hold work. You review each item first. |
| Onboarding Full Disk Access | Scanning works without it. Without Full Disk Access, some folders cannot be read, and Dustless lists them as not scannable instead of guessing their size. | Scanning works without it. Folders it cannot read are listed, never guessed. |
| Onboarding FDA, clear scan | The last scan could read everything it tried. This does not prove Full Disk Access is on. | The last scan read everything it tried. That does not prove access is on. |
| Cleanup confirm sheet | Select each item you want to delete. Unselected items will be kept. | Only the items you select are deleted. |
| Cleanup result, partial | Not everything was deleted. Open the details to see which paths were left and why. | Some items were left. Open the details to see which and why. |
| Cleanup result, permanent | These items were deleted permanently. They did not go through the Trash, so Dustless cannot undo this. | Deleted permanently, not through the Trash. This cannot be undone. |
| Scan permission notice | Dustless needs Files & Folders access to read caches in Desktop, Downloads or other protected folders. Grant it in System Settings, then scan again. | Allow Files & Folders access in System Settings, then scan again. |
| Scan waiting notice | macOS may be asking for access to a protected folder. Dustless cannot see the system prompt; if it is on screen, choose Allow. | macOS may be asking for folder access. If a prompt is showing, choose Allow. |
| Storage, move to Trash | This file will be moved to the Trash. It stays there until you empty the Trash. | Moves this file to the Trash, where it stays until you empty it. |
| Popover low-disk help | Opens the main window on Cleanup. Dustless scans only when you click scan. | Opens Cleanup. Nothing is scanned until you scan. |
| Settings low-disk footer | Dustless reads the startup disk's free space when the app opens, when the popover opens, after the Mac wakes and every 15 minutes. It does not scan the disk and sends no notifications. | Reads free space on launch, when the popover opens, on wake and every 15 min. No scan, no notifications. |
| Network note | Advanced operations change live network state and ask for your admin password on every run unless you remember the permission. Nothing is applied unless you press Run. | Advanced operations change live network state and ask for your password. Nothing runs until you press Run. |
| Simulator delete sheet | These simulators belong to runtimes that are no longer installed. Deleting them also deletes the apps, documents and saved state inside each one. This cannot be undone. | Their runtimes are gone. Deleting them also deletes the apps and data inside, and cannot be undone. |

Also shortened with the same rules: the AirDrop and Low Power Mode permission explanations (the sudoers path and "remove it in Settings" stay), the VM mode detail and note, the force-stop and network-run confirmations, the memory-pressure help, the skipped-items note, the app-uninstall partial, purge and self-uninstall lines, and the advanced hint.
