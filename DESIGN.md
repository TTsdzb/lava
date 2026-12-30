# Lava workspace

Use the [Lava design system](docs/ui-design.md) for Linux, Windows and Android. Before a vault opens, center a single column up to 500 dp wide in the scroll area at every window size. Show the Android permission card when access is needed. Otherwise offer one filled “打开知识库” button, available recent folders and an inline status line. Opening a vault loads its appearance from `.lava.json`. Create notes and customize appearance inside the vault.

Use a 4 dp spacing grid, Material Symbols Rounded, M3 typography and semantic palette pairs. Reserve semibold for document headings. Touch targets are at least 48 dp. UI text prefers Noto Sans CJK SC, Noto Sans SC and system sans-serif before the editor font fallback for Nerd Font glyphs. Code and the editor prefer the configured monospace family.

## Motion inventory

| Change | Native feedback | Reduced motion |
| --- | --- | --- |
| Hover, keyboard focus, press | M3 buttons use state layers, ripple and corner springs. Recent folders use the shared row wash. | Keep contrast and the focus outline. Skip ripple and motion. |
| Vault selection error | Update the reserved status line in place. | Immediate text update. |
| Window resizing | Keep the column centered and allow scrolling when it exceeds the available height. | Same direct layout. |

Tab focuses the open button, then recent folders. Space or Enter activates the focused action.

## M1 reading workspace

Read local Markdown in one centered column, with the folder tree as the primary navigation. Desktop uses a 44 pt bar, a rail, a collapsible 256 pt sidebar and an outline from 1200 dp. Below 840 dp the tree moves to a left sheet. Keep the reader and its tabs, history, disclosure overrides and zoom above the breakpoint. Use 48 dp controls on touch surfaces. TextView owns selection. Only code and diagrams have their own palettes. Counts always reflect the local scan.

The tree indents by 20 dp per level up to six steps. A folder’s 20 dp chevron slot aligns its 18 dp icon slot and label with those of its immediate files. The 240 dp outline separates its list icon and Title Medium header from the scroll area with a 1 dp divider. Indent each heading level by 20 dp and ellipsize long titles on one line.

### Motion inventory

| Change | Treatment | Reduced motion |
| --- | --- | --- |
| Hover, focus, press | Shared fast effects wash, stronger on press, visible focus ring. Rows stay stationary. | Immediate color and outline |
| Tab, tree, outline, rail and reading mode selection | Tonal selected surface, M3 effects spring. The switcher keeps a single active mode. | Immediate selection |
| Theme, task, playback and copy glyphs | Replace the glyph at a fixed size. Copy feedback follows the clipboard response. | Same direct feedback |
| Callout, directory and sidebar disclosure | Chevron follows open state. Remove concealed children from layout and accessibility. Keep reading position stable. | Immediate reflow |
| Spoiler | Inverse capsule changes to a tonal surface on reveal. Hide content from selection while concealed. | Immediate reveal |
| Note and banner arrival | Replace document in the reading scroll region, with no extra motion during checkbox writes. A dismissible status line reports actual results. | Direct update |
| Menu, task picker and file dialogs | Native menu, popover and modal presentation with focus return and outside or Escape dismissal. | Native reduced presentation |
| Mobile navigation | Left sheet slides over the reader with a scrim. Selecting a note dismisses it. | System reduced presentation |
| Image and diagram viewer | Modal over the current note. Track native pinch and pan directly. Zoom buttons settle to the chosen scale. | Jump to scale |
| Diagram and code loading | Static text until background work finishes. Replace with content or an error in place. | Same static placeholder |
| Audio and video | Progress follows player events. Seeking tracks the dragged value. Silence until explicit play. Stop and release on unmount. | Direct progress updates |
| Window size and keyboard | Reflow at breakpoints, preserve workspace data, keep dialogs clear of the keyboard. | Direct layout |

No decorative loops or sounds. Tab and Enter or Space reach controls, Alt+Left and Alt+Right navigate history, Ctrl+B controls the sidebar and Ctrl+W closes the active tab. Follow the platform back and Escape conventions for overlays.

## M2 writing workspace

The source pane and its gutter follow the selected code theme. Search and actions use the workspace palette. Keep the split handle and preview in place during edits. Compact windows use a horizontal 48 dp action strip above the keyboard.

### Motion inventory

| Change | Native feedback | Reduced motion |
| --- | --- | --- |
| Reading, editing and split | Tonal mode selection follows M3 state changes. Mount the active pane without moving the caret. | Immediate selection |
| Split width and scrolling | Track the handle directly with a primary hover and drag tint. Follow the driving scroll without easing. | Same direct tracking |
| Text, selection, completion and search | Native caret and popup. Highlight matches in place. Find and replace opens above the text and returns focus on dismissal. | Direct feedback |
| Preview and local save | Replace parsed blocks after the typing pause. Change the save label in place. | Same update |
| Font download | Show progress or a retry message inline, then remeasure the font on registration. | Same status |
| Toolbar and keyboard | Use shared hover, focus and press feedback. Track the system keyboard inset. | Immediate state layers and insets |

## M3 commands and shortcuts

Use one workspace dialog to open a note or heading and run commands. The top bar
opens commands on desktop and touch screens. Mod+P starts with notes, F1 starts
with commands, and typing > switches modes. Keep the input focused while the
list changes. Use the keyboard or tap a result. Shortcut settings replace the
palette and show each recorded binding beside its command.

### Motion inventory

| Change | Native feedback | Reduced motion |
| --- | --- | --- |
| Open and dismiss | Modal presentation over a scrim, focus in search, return to the workspace on dismissal | Native reduced presentation |
| Mode, result and recorder focus | Tonal selection, hover and press layers, fast color transitions and keyboard outline | Immediate colors and outline |
| Query and shortcut changes | Refresh matching rows and key labels in place | Same direct feedback |
| Formatting and save | Keep editor scroll position, update save label and parsed preview in place | Same direct feedback |

## M4 media

Keep insertion at the editor caret. The pending counter opens a queue above the
sidebar footer. Cleanup is a separate, manually opened dialog with an explicit
selection and a second confirmation before permanent deletion on Android.

### Motion inventory

| Change | Native feedback | Reduced motion |
| --- | --- | --- |
| Queue and missing tool | Reveal in place. Shared row hover, focus and press layers. Progress follows the encoder. | Immediate colors and progress |
| Cleanup and mobile picker | Native dialog over a scrim. Keep selection and protected labels visible together. | Native reduced presentation |
| Insertion and image fallback | Update the editor, preview and image in place. Keep the current note and scroll position. | Same direct update |

## M5 search, conflict resolution and preferences

Keep the reading position while browsing in a side panel. On narrow screens use
a full page with a back action. Settings separate device preferences from shared
vault preferences. Review both versions before committing a conflict resolution.

| Change | Native feedback | Reduced motion |
| --- | --- | --- |
| Search, backlinks and settings navigation | Tonal selected row and shared focus, hover and press layers. Present narrow pages and settings in a modal. | Immediate selection and native reduced presentation |
| Query and watcher updates | Update counts, validation, matching spans and results in place. Reveal the selected match in the document. | Same direct feedback |
| Conflict choices | Keep the diff stationary and refresh the numbered preview and choice indicators in place. | Same direct feedback |
| Appearance and seed | Circular reveal on light or dark change. Swatches show the saved choice. | Immediate palette and check |
| Preferences | Follow slider drag directly. Keep validation and progress next to the control. | Immediate values |

## M6 adaptive shell and storage

The app window owns device sessions, the active vault and its workspace, search,
media, fonts and theme. The theme provider wraps one Workbench. Its first-launch
screen shows either the permission card or the vault picker with recent folders.
Opening a vault mounts the shell. Changing width switches the navigation and pane
layout while retaining the workspace, tabs and drafts.

| Width in dp | Navigation and content |
| --- | --- |
| Compact below 600 | Mobile bar, left file drawer, one reader with a floating pencil or one editor with the keyboard toolbar. Search and backlinks open over the document. |
| Medium 600–839 | Mobile bar, 80 dp rail, file drawer and a single pane. Backlinks open from the right. |
| Expanded 840–1199 | Tab strip, 80 dp rail with a pencil, persistent sidebar, reading, editing or split panes. Split hides the file tree. |
| Large from 1200 | Desktop bar, compact rail, persistent sidebar, tabbed document and right outline or backlinks. |

### Motion inventory

| Change | Native feedback | Reduced motion |
| --- | --- | --- |
| Grant, resume, recent folder and private vault | Replace guidance with the available actions or restored workspace. Keep errors inline. | Same direct change |
| Empty reader and index activity | Replace the empty state on note open. Show a static indexing line only during work. | Same static feedback |
| Tab list and unsaved state | Anchored M3 menu, active check, dirty dot and selection wash. | Native reduced menu and immediate marks |
| Edit pencil, search and back | Shared hover, press and focus layers. Change the pane directly and dismiss one surface per back action. | Immediate colors, native reduced overlays |
| Resize and restore | Keep the requested split, render just the editor below 840 dp. Restore valid tabs in saved order without animating each open. | Direct layout |
| Theme | A 480 ms circular shader reveal with a fade fallback follows light and dark changes. | A fixed transition key skips theme changes while reduced motion is on. |

No new sounds or repeating animations. Native controls own their motion preferences.
