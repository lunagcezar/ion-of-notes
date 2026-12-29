# Spec 211 - Page cover editor

The supplied cover screenshots show a full-width image, a gallery of gradients, file and URL input, and vertical repositioning with explicit save and cancel. Use native picker components and procedural colors.

- Given a page without a cover, when Add cover is clicked, then a built-in gradient is immediately visible.
- Given a cover, when Change is activated, then gallery, upload, URL, and remove controls are available. The gallery also builds custom two-color gradients.
- Given an image with vertical overflow, when dragged in reposition mode, then the preview updates without changing the page. Save persists the vertical crop and Cancel restores the previous view.
- Given a cover, when downloaded, then the image or a PNG generated from the gradient is saved through the chosen file destination.
- Given legacy pages, their existing cover references continue to resolve.

Tests: verify aspect ratio, crop limits, existing document compatibility, and patch persistence across a SQLite reopen. Implement the cover data and geometry, connect the picker and drag interaction, then verify against the regular desktop and API seams.

The geometry and SQLite tests initially failed to compile because the crop and cover metadata were absent. The final suite exercised the gallery, drag, save and cancel in desktop frames and the page PATCH through a SQLite reopen.
