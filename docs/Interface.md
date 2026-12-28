# Tandem interface specification

## Halo is the default

Use neutral greys only. Depth comes from steps between surfaces: shell #090909, sheet #121212, cards #1B1B1B, user message #242424, outlines #2B2B2B. Text is #ECECEC, secondary text #989898 and the primary action white. Use 14 px corners and Inter with Commit Mono. Agents differ by lightness, so always pair the shade with a name or mark. Code is coloured by brightness: names shine and comments step back.

Light has one meaning each time it appears. Near the pointer it shows what is reachable. Travelling round the message box or an avatar it means work is running. Do not use it as decoration elsewhere.

Movement lives in `ui/motion.rs`. Every effect must land on the ordinary still layout, stop requesting frames once settled, and disappear when Animations is off. Shift painted shapes, never layout or hit targets. Springs are critically damped: no bounce. The work light pauses while the window is in the background.

Text fonts may define symbols in the private use area. `theme::face` removes them so icons always come from the icon font.

On upgrade, move an unmodified Resend look (corner radius aside) to Halo once and save the previous look. Keep customised palettes.

## Resend

Use black surfaces, 1 px graphite (#292D30) outlines, white headings and actions, #F0F0F0 text and #A1A4A5 secondary text. Reserve violet (#9281F7) for code and identifiers. Keep status colours meaningful. Use 16 px corners for cards and code, 6 px for outlined controls, no decorative shadows and 150 ms transitions with reduced motion respected. Keep the spacing scale below. Use bundled [Inter](https://github.com/google/fonts/tree/main/ofl/inter) for UI and [Commit Mono](https://github.com/eigilnikolajsen/commit-mono/releases/tag/v1.143) for code. Both licences ship in Settings → Fonts.

## Monochrome is the base

Use [Apple HIG accessibility](https://developer.apple.com/design/human-interface-guidelines/accessibility) as the starting point. Keep the primary task visible, respect user controls for text and motion, support keyboard navigation and pair colour with a name, symbol or state. Preserve familiar Windows shortcuts and window controls.

Define defaults in `Palette::default` and resolve them once per theme in `ui/theme.rs`. Presets and Shuffle may change colour roles, syntax, pattern and intensity. Share layout metrics across presets. Resend also sets fonts, outlines and corner radii. Preserve explicit edits in saved looks.

| Role | Monochrome |
| --- | --- |
| Navigation and recessed areas | #0D0D0D |
| Workspace | #151515 |
| Cards, fields and controls | #262626 |
| User message | #393939 |
| Decorative divider | #404040 |
| Secondary text | #B8B8B8 |
| Main text | #F3F3F3 |
| Primary action and focus | #F8F8F8 |

Keep critical diagnostics red with an explicit explanation. Content such as syntax, terminal output, media and application marks may retain its own colours. Check text against its actual fill, including hover, selection and pressed states. Target 4.5 to 1 for text and 3 to 1 for essential non-text information. A decorative divider alone cannot identify an interactive control.

## Layout

Use one 4-point unit for fixed spacing, following [Fluent layout](https://fluent2.microsoft.design/layout) and the semantic spacing approach in [Atlassian foundations](https://atlassian.design/foundations/spacing). Use 4 for tightly related elements, 8 between controls, 12 inside groups, 16 between groups, 24 between sections and 32 for generous separation. Compact mode uses the same increments. Snap adjustable gaps to this scale. Text metrics, outlines, icon artwork, fluid centring and platform safe areas are independent of spacing.

Use equal halves and full spans inspired by the [Carbon 2x grid](https://www.carbondesignsystem.com/building-blocks/foundations/2x-grid/guidelines). Divide the space left after subtracting gutters. Use the available panel width after navigation and inspectors, following [Material adaptive lists](https://m3.material.io/components/lists/guidelines).

| Available points | Page inset | Arrangement |
| --- | --- | --- |
| Below 600 | 12 | Stack labels above controls, wrap choices |
| 600–839 | 16 | Paired settings columns when text fits, single card column |
| 840 and above | 24 | Allow paired cards and Studio panes |

Keep prose centred at a default maximum of 820 points. Usage charts can grow to 1000. Keep the navigation and inspector mutually exclusive below a 1050-point workspace. Let large text force a stack sooner. Preserve measured widths for resizable panels. Use horizontal scrolling only for intrinsically wide content such as code.

## Type and interaction

Use [Ant typography](https://ant.design/docs/spec/font/) as the desktop reading baseline. Use 14-point body and button text, 12 for captions, 13 for secondary labels and code, 16 for emphasis, 18 for subheads and 20 for headings. Use about 1.5 line spacing for reading. Keep user font, code font and zoom settings independent. Use 16-point web inputs and native SwiftUI text styles on phones.

Use a 12-point base corner radius. Aim for 28-point desktop controls, at least 24 in compact mode and 44-point touch targets. Keep visual focus distinct from selection. Give custom controls an accessible name, role, enabled state and selected state where relevant. Keep animation and smooth scrolling independently adjustable.

## Menus, dropdowns and dialogs

- Use `show_choices` for combo boxes. Constrain the closed label to its control. Wrap the open list and let it scroll, with a maximum height of 384 points.
- Use `menu_body` for toolbar popovers and context menus. Apply 8 points of frame padding, 8 horizontal and 4 vertical inside buttons, and 4 between rows. A command reserves a 32-point leading area and expands vertically to fit the label. Use the same command list for right-click and the message actions button.
- Use the window frame with 16 points of padding for dialogs. Use `dialog_body` to keep long content and confirmation actions reachable. Leave at least 64 points in total for the frame and surrounding space on each axis.
- Give keyboard focus a visible 2-point outline. Keep focus and selection separate. Phone sheets have a visible dismissal button and return focus to their opener when dismissed.

## Review before release

- Compare the same view under Monochrome, a light theme, a dark theme and Shuffle. Check text on every layer, including tinted backgrounds.
- Resize through the boundaries above with the inspector open, then increase text size. Check that editing, sending, cancellation and all toolbar actions remain reachable.
- Tab through menus, dialogs, choices and switches. Verify names and states using a screen reader. Check reduced motion and compact density.
- Run `cargo test --features harness` with the repository target directory. Use Design Preview with isolated data for visual review.
