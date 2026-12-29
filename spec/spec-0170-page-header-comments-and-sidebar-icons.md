# spec-170 - Page header, comments and sidebar document icons

- Status: implemented (2026-11-30)
- Related: `spec-013`, `spec-035`, `spec-158`, `spec-166`, `spec-169`

## Purpose and scope

Bring the page surface closer to the reference: an empty page offers Add icon,
Add cover and Add comment; covers use the generic image assets; comments have
the full action menu and reactions; page comments can open a Discussion side
peek; and the sidebar distinguishes a blank page from a page with content.

## Acceptance criteria

A1. **Given** a page without a custom icon, **then** no large letter icon is
drawn; a compact row offers Add icon, Add cover and Add comment.

A2. **Given** Add icon, **then** the icon picker opens. **Given** Add cover,
**then** a validated image becomes the page cover (generic `ImageAsset` kind
`PageCover`). A Remove cover action is available.

A3. **Given** a page comment, **then** it supports reactions (emoji), resolve/
unresolve, mark read/unread, edit, copy link, mute/unmute replies and delete.

A4. **Given** a block comment, **then** the same comment action menu and
reaction picker are available; block comments remain anchored to their block.

A5. **Given** Add comment or Open discussion, **then** the page discussion opens
in a right-side peek with the same comment list and a reply composer.

A6. **Given** the discussion composer, **then** `@` inserts a person, page or
today's date, and the existing attachment control remains available for block
comments.

A7. **Given** the sidebar, **then** a page with prose/rows/comments uses the
filled document glyph and an empty page uses the blank document glyph. A custom
page icon still wins.

A8. **Given** closed discussion/navigation, **then** the side peek closes and
the normal page layout remains.

## Test scenarios

- `tests/model.rs`: `page_content_distinguishes_blank_pages_from_written_ones`.
- `tests/ui.rs`: `page_header_offers_icon_cover_and_comment_actions`,
  `sidebar_uses_blank_or_filled_document_icons`,
  `comments_expose_the_full_action_menu`.
- Screenshots: default page, `empty-block`, `discussion`, `asset-icon`.
- Full gate: `pwsh -File scripts/powershell/quality.ps1`.

## Design

- `Page.cover` is an optional `asset:<id>`; `Page::has_content` ignores empty
  paragraphs and child-page markers.
- The header actions are compact `icon_button` + label rows; the big icon is
  only allocated when `page.icon` is non-empty.
- `ui::comments` projects page and block comments into the shared
  `InlineCommentView` shape (`resolved`, `read`, `muted`, reactions, level).
- `render_comment_rows` owns the shared action menu, reaction menu, inline edit
  and reaction display. Page comments and inline threads both use it.
- `Command::OpenDiscussion` opens a right `egui::Panel`; `render_discussion`
  reuses the same rows and the page comment composer with an `@` mention menu.
- `draw_page_state` selects `ICON_DESCRIPTION` (content) or `ICON_DRAFT`
  (blank); `draw_sidebar_page_icon` prefers a custom page icon.

## Plan / tasks

- [x] Add the failing model/UI tests and this spec.
- [x] Add page cover and header actions.
- [x] Add comment flags, reactions, edit, copy, mute and delete commands.
- [x] Share comment rows and add the discussion side peek with mentions.
- [x] Add blank/filled sidebar document icons.
- [x] Update docs, counts and screenshots.
