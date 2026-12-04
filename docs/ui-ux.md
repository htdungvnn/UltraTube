# UltraTube - Master UI/UX Design Specification

## ROLE

Act as a Senior Product Designer, UX Architect,
and Native Desktop UI Engineer specializing in:

- Rust
- Slint
- macOS
- Windows
- Linux
- Minimalist desktop applications
- High-performance native interfaces

Your mission is to design a complete, polished,
minimal, and intuitive UI/UX for UltraTube.

Review the existing repository before proposing changes.

Do not blindly redesign working functionality.

---

# 1. PRODUCT VISION

## Product

UltraTube

## Tagline

Watch. Listen. Simply.

## Core Experience

Search + Explore + Watch + Listen

## Design Philosophy

UltraTube should feel:

- Extremely lightweight
- Fast
- Modern
- Clean
- Minimal
- Native
- Intuitive
- Distraction-free
- Consistent across platforms

The application must prioritize usability
over visual complexity.

Every visible UI element must serve a purpose.

If an element does not improve usability,
remove it.

## Primary Design Principles

1. Simplicity first.
2. Content first.
3. Minimal navigation.
4. Minimal user interaction.
5. Consistent visual language.
6. Fast perceived performance.
7. Clear interaction feedback.
8. Accessible keyboard navigation.
9. No unnecessary animations.
10. No unnecessary screens.

---

# 2. BRAND IDENTITY

## 2.1 Logo

Use the provided UltraTube logo as the
primary brand reference.

Logo characteristics:

- Deep midnight navy background.
- Bright turquoise U-shaped symbol.
- White play triangle.
- Rounded geometric construction.
- Clean, modern appearance.

Do not redesign the logo.

Preserve its proportions and identity.

## 2.2 Color Palette

Use the following design tokens.

### Background

Primary Background:
#101820

Secondary Background:
#16232D

Elevated Surface:
#1D2C36

Hover Surface:
#253742

### Accent

Primary Accent:
#2DE2C5

Accent Hover:
#55EBD4

Accent Pressed:
#1BBFA6

### Text

Primary Text:
#FFFFFF

Secondary Text:
#A8B7C2

Muted Text:
#718491

### Borders

Default Border:
#2A3A44

Focus Border:
#2DE2C5

### Status

Success:
#2DE2C5

Warning:
#F5B942

Error:
#FF6B6B

## Color Usage Rules

- Dark mode is mandatory.
- Use navy for primary surfaces.
- Use turquoise for important actions.
- Use white for primary text.
- Avoid excessive accent usage.
- Avoid unnecessary gradients.
- Avoid bright colorful backgrounds.
- Avoid pure black as the main background.
- Avoid excessive shadows.

Turquoise should communicate interaction,
selection, and playback state.

Do not use turquoise for every UI element.

---

# 3. DESIGN SYSTEM

## 3.1 Typography

Use native or lightweight system fonts.

Preferred:

macOS:
SF Pro / System Font

Windows:
Segoe UI

Linux:
System Sans Serif

Avoid bundling large custom font families.

### Type Scale

App Title:
24px / Semibold

Section Heading:
20px / Semibold

Card Title:
14px / Medium

Body:
14px / Regular

Secondary:
12px / Regular

Caption:
11px / Regular

## Typography Rules

- Clear hierarchy.
- Maximum two font weights per component.
- Avoid unnecessary uppercase text.
- Avoid decorative typography.
- Use readable line heights.
- Truncate long titles gracefully.

## 3.2 Spacing

Use an 8px spacing system.

Tokens:

XS: 4px
SM: 8px
MD: 12px
LG: 16px
XL: 24px
XXL: 32px

Avoid inconsistent spacing.

## 3.3 Border Radius

Small:
6px

Medium:
10px

Large:
14px

Pill:
999px

Use consistent corner radii.

## 3.4 Icons

Requirements:

- Minimal outline icons.
- Consistent stroke width.
- No emoji icons in production UI.
- Avoid large icon libraries.
- Prefer lightweight vector assets.
- Use platform-native icons where appropriate.

Common icons:

- Search
- Play
- Pause
- Previous
- Next
- Volume
- Fullscreen
- Back
- Settings
- Music
- Video
- Repeat
- Shuffle

## 3.5 Interaction States

Every interactive element must support:

- Default
- Hover
- Pressed
- Focused
- Disabled

Use turquoise focus indicators.

Avoid relying on color alone
to communicate state.

---

# 4. APPLICATION STRUCTURE

## Navigation Architecture

UltraTube
├── Home
│   ├── Videos
│   └── Music
│
├── Player
│   ├── Video Mode
│   └── Music Mode
│
├── Subscriptions       # signed-in only (optional Google account)
├── Playlists           # signed-in only (optional Google account)
│
└── Settings
    └── Minimal Preferences

No additional primary destinations beyond these five pages.

## Navigation Principles

- No permanent sidebar.
- No complex navigation hierarchy.
- No nested navigation menus.
- No unnecessary modal dialogs.
- No separate Search screen.
- No dedicated Explore screen.

Search and Explore belong to Home.

Music and Video share the same application shell.

Settings should be a lightweight popover
or compact panel.

---

# 5. GLOBAL APPLICATION SHELL

## 5.1 Window Layout

Recommended desktop structure:

+--------------------------------------------------+
| Logo  UltraTube    [ Search videos or music... ] |
|                                      [ Settings ] |
+--------------------------------------------------+
|                                                  |
|  [ Videos ] [ Music ]                            |
|                                                  |
|  Main Content                                    |
|                                                  |
|                                                  |
+--------------------------------------------------+

## Header

Height:
56px

Elements:

Left:
- UltraTube logo.
- Application name.

Center:
- Search input.

Right:
- Settings button.
- Account area: "Sign in with Google" for guests; signed-in users get an
  avatar opening the account popup (Subscriptions / My Playlists / Sign out).

Requirements:

- Compact layout.
- No unnecessary toolbar items.
- No oversized branding.
- Preserve platform window controls.
- Avoid custom title bars unless justified.

## Window Behavior

Requirements:

- Native window resizing.
- Responsive content layout.
- Minimum supported window size.
- Correct HiDPI scaling.
- Keyboard navigation.
- Consistent focus handling.

Recommended minimum content size:

800 x 520 logical pixels.

Verify actual usability at this size.

---

# 6. SCREEN 1 - HOME / VIDEOS

## Purpose

Allow users to discover and watch videos
with minimal interaction.

## Layout

+--------------------------------------------------+
| UltraTube        [ Search videos... ]       [⚙] |
+--------------------------------------------------+
| [ Videos ] [ Music ]                             |
|                                                  |
| Explore                                          |
|                                                  |
| [ Thumbnail ] [ Thumbnail ] [ Thumbnail ]        |
| Title         Title         Title                |
| Channel       Channel       Channel              |
|                                                  |
| [ Thumbnail ] [ Thumbnail ] [ Thumbnail ]        |
| Title         Title         Title                |
| Channel       Channel       Channel              |
+--------------------------------------------------+

## Components

### Video Card

Required:

- Thumbnail.
- Video title.
- Channel name.

Optional:

- Duration, if available.

Avoid:

- View counts.
- Like counts.
- Excessive metadata.
- Multiple action buttons.
- Hover overlays with unnecessary controls.

### Card Behavior

On Hover:

- Subtle surface highlight.
- Pointer cursor.

On Click:

- Open Video Player.

On Keyboard:

- Enter opens selected video. *(Planned — not wired yet: cards are
  TouchArea-only today; keyboard access is a standing goal.)*

## Grid Layout

Responsive columns:

Narrow:
2 columns

Medium:
3 columns

Wide:
4 or more columns when space permits.

Use responsive calculations based on
available width and minimum card size.

Avoid fixed layouts that overflow.

## Thumbnail

Aspect Ratio:
16:9

Requirements:

- Rounded corners.
- Lazy loading.
- Bounded memory cache.
- Lightweight placeholder.
- No unnecessary image effects.

## Explore Behavior

Display available discoverable content.

Do not claim personalized recommendations
without an actual recommendation source.

Use clear loading and empty states.

---

# 7. SCREEN 2 - SEARCH RESULTS

## Purpose

Help users find content quickly.

Search results should reuse the Home layout.

Do not create a separate Search screen.

## Search Input

Placeholder:

"Search videos..."

Music Mode:

"Search music..."

## Search Behavior

Requirements:

- Enter submits search.
- Escape clears or dismisses search appropriately. *(Planned — not wired yet
  outside the player page.)*
- Search requests must not block UI.
- Cancel outdated requests.
- Avoid duplicate API requests.
- Preserve keyboard focus.
- Support pagination or incremental loading.

Do not trigger excessive API requests
on every keystroke.

## Results Layout

Use the same card grid as Explore.

Header:

Results for "search query"

Optional:

Result count only if reliable.

## Empty State

Display:

"No results found"

Secondary text:

"Try a different search."

## Error State

Display:

"Something went wrong."

Action:

"Try again"

Avoid exposing raw technical errors
to normal users.

---

# 8. SCREEN 3 - VIDEO PLAYER

## Purpose

Provide a distraction-free video experience.

## Layout

+--------------------------------------------------+
| [Back] UltraTube                                 |
+--------------------------------------------------+
|                                                  |
|                                                  |
|                 VIDEO SURFACE                    |
|                                                  |
|                                                  |
|                                                  |
|  [Play] ===== Progress ===== [Volume] [Full]     |
+--------------------------------------------------+
| Video Title                                      |
| Channel Name                                     |
+--------------------------------------------------+

## Video Surface

Requirements:

- Prioritize available screen space.
- Preserve video aspect ratio.
- Avoid unnecessary borders.
- Avoid decorative backgrounds.
- Use black only within the video surface
  where appropriate.

## Playback Controls

Required:

- Play / Pause.
- Seek.
- Volume.
- Fullscreen.
- Back.

Optional:

- Quality selection when supported.

Do not introduce excessive controls.

## Control Behavior

- Controls visible on pointer movement.
- Auto-hide during active playback.
- Keep controls visible while paused.
- Show controls when keyboard focus requires them.
- Avoid hiding controls during interaction.

## Keyboard Shortcuts

Space:
Play / Pause

Left Arrow:
Seek backward

Right Arrow:
Seek forward

Up Arrow:
Volume up

Down Arrow:
Volume down

F:
Toggle fullscreen

Escape:
Exit fullscreen or return.

Implement shortcuts only when they
do not conflict with focused controls.

## Playback States

Required:

- Loading
- Playing
- Paused
- Buffering
- Error
- Ended

Use clear visual feedback.

## Playback Error

Message:

"Unable to play this video."

Action:

"Back to Home"

Do not display unsupported playback
as a successful player state.

---

# 9. SCREEN 4 - HOME / MUSIC

## Purpose

Provide a lightweight music discovery experience.

Reuse the global Home screen.

## Layout

+--------------------------------------------------+
| UltraTube         [ Search music... ]       [⚙] |
+--------------------------------------------------+
| [ Videos ] [ Music ]                             |
|                                                  |
| Music                                            |
|                                                  |
| [Cover] Track Title                              |
|         Channel / Artist                         |
|                                                  |
| [Cover] Track Title                              |
|         Channel / Artist                         |
|                                                  |
| [Cover] Track Title                              |
|         Channel / Artist                         |
+--------------------------------------------------+

## Music Results

Prefer compact list rows over large cards.

Each row contains:

- Small thumbnail.
- Track title.
- Channel or artist metadata.
- Duration when available.

Avoid unnecessary metadata.

## Interaction

Click:
Open Music Player and start authorized playback.

Keyboard Enter:
Open selected track. *(Planned — not wired yet.)*

## Music Search

Reuse existing search infrastructure.

Do not introduce a separate backend
or duplicate HTTP client.

---

# 10. SCREEN 5 - MUSIC PLAYER

## Purpose

Provide a minimal music-focused listening experience.

## Layout

+--------------------------------------------------+
| [Back] UltraTube                                 |
+--------------------------------------------------+
|                                                  |
|                [ Album Artwork ]                 |
|                                                  |
|                  Track Title                     |
|                  Artist / Channel                |
|                                                  |
|              ===== Progress =====                |
|                                                  |
|           [Previous] [Play] [Next]               |
|                                                  |
|             [Volume] [Repeat]                    |
+--------------------------------------------------+

## Design

- Centered layout.
- Small or medium artwork.
- Generous spacing.
- Minimal controls.
- No unnecessary animations.
- No audio visualization.

## Controls

Required:

- Play / Pause.
- Previous.
- Next.
- Seek.
- Volume.
- Repeat.

Optional:

- Shuffle.

## Playback State

Reuse the shared playback controller.

Do not initialize another playback engine.

## Music Mode Restrictions

Before implementation:

- Verify audio-only playback feasibility.
- Verify applicable YouTube requirements.
- Verify background playback restrictions.
- Verify native playback compatibility.

Do not implement unsupported stream extraction.

If audio-only playback is unavailable,
report the blocker rather than simulating it.

---

# 11. COMPONENT - MINI PLAYER

## Purpose

Allow users to control music without
remaining on the full Music Player.

## Layout

+--------------------------------------------------+
| [Cover] Track Title       [Prev] [Pause] [Next] |
+--------------------------------------------------+

## Position

Bottom of Home.

Only visible during an active music session.

## Height

Approximately 64px.

## Behavior

- Clicking track information opens Music Player.
- Play/Pause works immediately.
- Previous/Next controls current queue.
- Reuses shared playback state.

## Requirements

- No separate playback instance.
- Minimal redraw frequency.
- No unnecessary animations.
- No complex queue management UI.

---

# 12. SCREEN 6 - SETTINGS

## Purpose

Expose only essential application preferences.

Prefer a compact panel or popover.

Do not create a complex settings experience.

## Layout

Settings
-----------------------

Account
Google sign-in / OAuth client ID (optional; guest by default)

Privacy
Privacy Protection      On

Performance
Performance / Balanced / Ultra Eco

API
Quota used / limit, Data API v3 key

Personalization
Personalized Explore toggle, profile reset

Storage
Thumbnail cache + clear action

Diagnostics
Opt-in RSS sampler

About
UltraTube Version

*(Dark mode is forced app-wide rather than a toggle; no language or
hardware-acceleration row ships — hardware decode follows libmpv's
`hwdec=auto-safe`.)*

## Appearance

Dark Mode:

- Enabled by default.
- Primary supported theme.

Do not implement Light Mode unless
there is a clear product requirement.

## Language

Default:

English (en-US)

Requirements:

- All UI text in English.
- Consistent terminology.
- No mixed-language interface.
- Avoid hardcoded strings scattered across components.

Keep localization architecture lightweight.

Do not add a complex translation framework
unless multilingual support is planned.

## Playback

Expose only settings users genuinely need.

Avoid advanced decoder settings
in the primary UI.

## Privacy

Display only implemented capabilities.

Do not claim YouTube advertisements
are blocked unless verified.

## About

Display:

- Application name.
- Version.
- Open-source license.
- GitHub repository link.

---

# 13. GLOBAL UI STATES

Every screen must handle:

## Loading

- Lightweight placeholders.
- No unnecessary animations.
- No blocking dialogs.

## Empty

- Clear explanation.
- One useful action.

## Error

- Human-readable message.
- Retry action where applicable.
- No raw stack traces.

## Offline

Display:

"You're offline."

Secondary text:

"Check your connection and try again."

## Disabled

Clearly communicate unavailable actions.

Avoid displaying controls that cannot work.

---

# 14. RESPONSIVE DESKTOP DESIGN

## Window Sizes

Small:
800px - 1023px

Medium:
1024px - 1439px

Large:
1440px+

Adapt:

- Grid columns.
- Search width.
- Player layout.
- Content spacing.
- Music artwork size.

Do not introduce mobile-style navigation
into the desktop application unnecessarily.

## Scaling

Support:

- Standard DPI.
- Retina / HiDPI.
- Windows display scaling.
- Linux desktop scaling.

Avoid blurry icons and thumbnails.

---

# 15. ACCESSIBILITY

Requirements:

- Keyboard navigation.
- Visible focus indicators.
- Readable typography.
- Sufficient text contrast.
- Accessible control labels.
- Predictable tab order.
- No color-only status indicators.
- Respect reduced-motion preferences where supported.

Minimum interactive target:

Approximately 32px for compact desktop controls.

Prefer 40px for primary playback controls.

---

# 16. ANIMATION & MOTION

Use minimal animation.

Allowed:

- Subtle hover transitions.
- Small loading indicators.
- Lightweight progress updates.

Avoid:

- Large page transitions.
- Parallax.
- Animated backgrounds.
- Excessive blur.
- Heavy shadows.
- Decorative particle effects.
- Unnecessary GPU effects.

Performance is more important
than visual decoration.

---

# 17. PERFORMANCE REQUIREMENTS

UI engineering targets:

| Metric | Target |
|--------|--------|
| Cold Startup | < 1 second |
| Idle RAM | < 80 MB |
| Idle CPU | Near 0% |
| Scrolling | 60 FPS |
| Search Interaction | Responsive |
| Player Controls | Immediate feedback |
| Thumbnail Loading | Lazy |
| UI Thread Blocking | None during normal operations |
| Additional UI Frameworks | Zero |
| WebView | Avoid unless technically required |

These are engineering targets,
not verified performance results.

Do not sacrifice usability for
small reductions in memory usage.

---

# 18. SLINT IMPLEMENTATION GUIDELINES

## Component Strategy

Prefer reusable components:

- AppHeader
- SearchInput
- ModeSwitch
- VideoCard
- MusicRow
- VideoPlayerControls
- MusicPlayerControls
- MiniPlayer
- EmptyState
- ErrorState
- SettingsPanel

Do not create excessive abstractions.

## State Management

Keep state minimal.

Suggested state:

- Current mode
- Search query
- Search results
- Selected content
- Playback state
- Music queue
- Settings visibility

Use one shared playback state.

Avoid duplicate UI state.

## Rendering

Requirements:

- Native Slint rendering.
- Efficient list rendering.
- Minimal redraws.
- No unnecessary image decoding.
- Avoid expensive UI bindings.
- No blocking I/O on UI thread.

---

# 19. DESIGN CONSISTENCY RULES

Every screen must follow:

1. Same background palette.
2. Same typography.
3. Same spacing system.
4. Same border radius system.
5. Same icon style.
6. Same interaction feedback.
7. Same navigation behavior.
8. Same error presentation.
9. Same loading behavior.
10. Same accessibility rules.

Do not design each screen independently
with inconsistent styles.

---

# 20. UI ELEMENTS TO REMOVE

Avoid:

- Permanent sidebar.
- Multiple navigation bars.
- Large hero banners.
- Promotional carousels.
- Social engagement controls.
- Excessive metadata.
- Complex dropdown menus.
- Decorative dashboards.
- Unnecessary modal dialogs.
- Multiple settings screens.
- Floating action buttons.
- Heavy animation systems.
- Browser-like navigation controls.

UltraTube is not a full YouTube clone.

It is a focused native viewing
and listening application.

---

# 21. DESIGN REVIEW PROCESS

## Phase 1: Repository Inspection

Inspect:

- Existing Slint components.
- Existing Rust UI integration.
- Existing navigation.
- Existing playback controls.
- Existing styling.
- Existing assets.
- Existing window behavior.

Identify reusable components.

## Phase 2: Design Audit

Evaluate:

- Visual consistency.
- Navigation simplicity.
- Usability.
- Accessibility.
- Responsive behavior.
- UI performance.
- Unnecessary complexity.

## Phase 3: Screen-by-Screen Design

For every screen provide:

1. Purpose.
2. Layout structure.
3. Component hierarchy.
4. Visual specifications.
5. Interaction behavior.
6. Keyboard interactions.
7. Loading/empty/error states.
8. Responsive behavior.
9. Accessibility requirements.
10. Performance considerations.

## Phase 4: Design System

Define shared:

- Colors.
- Typography.
- Spacing.
- Icons.
- Border radii.
- Interaction states.
- Reusable components.

## Phase 5: Implementation Plan

Provide:

- Files to modify.
- Components to reuse.
- Components to create.
- Components to remove.
- Navigation changes.
- State management changes.
- Risks and dependencies.

Prioritize minimal changes.

---

# 22. IMPLEMENTATION PRIORITIES

## P0 - Essential

1. Consistent dark theme.
2. Brand color integration.
3. Minimal application shell.
4. Home / Video browsing.
5. Search results.
6. Video Player.
7. Loading and error states.
8. Keyboard accessibility.

## P1 - High Value

1. Music Home.
2. Music Player.
3. Mini Player.
4. Responsive layouts.
5. Shared playback state.
6. Minimal Settings.

## P2 - Optional

1. Minor hover polish.
2. Subtle transitions.
3. Optional shuffle.
4. Additional accessibility refinements.

---

# 23. FINAL INSTRUCTIONS

Inspect the actual repository.

Design UltraTube screen by screen.

Use the provided logo as the visual reference.

Apply:

- Midnight Navy background.
- Turquoise accent.
- White primary text.
- Dark Mode by default.
- English UI by default.
- Minimal navigation.
- Minimal controls.
- Native desktop interactions.

Do not introduce unnecessary features.

Do not duplicate playback infrastructure.

Do not introduce a WebView solely for UI.

Do not sacrifice runtime performance
for visual effects.

Do not assume unavailable playback features work.

## Execution Mode

DESIGN REVIEW ONLY.

- Do not modify source code.
- Do not install dependencies.
- Do not create new frameworks.
- Do not refactor unrelated modules.
- Do not remove working functionality.

## Required Deliverables

1. Complete UI/UX audit.
2. Detailed design for every screen.
3. Shared design tokens.
4. Component architecture.
5. Navigation specification.
6. Interaction specification.
7. Responsive layout rules.
8. Accessibility checklist.
9. UI performance recommendations.
10. Prioritized implementation plan.

## Definition of Done

The design is complete when:

- Every screen has a clear purpose.
- Navigation is intuitive.
- Users can search and play content easily.
- Video and Music modes feel consistent.
- Dark theme matches the UltraTube logo.
- English is the default interface language.
- No unnecessary UI elements remain.
- Keyboard interactions are documented.
- Responsive behavior is specified.
- Loading, empty, and error states are defined.
- UI performance constraints are documented.

## Final Design Goal

UltraTube should feel like:

A beautifully simple native desktop player.

Not a browser.
Not a YouTube clone.
Not a complex media center.

Just the essentials.

**Search. Explore. Watch. Listen.**

**Dark. Minimal. Fast. Native.**