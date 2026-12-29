# Spec 319 — Image action menu

Image 2 shows a searchable image menu beside the image. Use the desktop's existing controls and popup style.

- Given an image, when its Comment control is activated, then open the existing block comment composer at the image, including for a new thread.
- Given an editable image, when its actions open, then search the available actions. Delete removes the entire block. Move to lists writable destinations and appends the image to the selected page.
- Given an image moved between pages, when the change is saved, then carry the block ID, media, caption, crop and block discussions with it in one workspace snapshot.

Cross-page moves use the existing atomic workspace write. That write is available in local sessions and to workspace owners on a remote server.

Exercise the image toolbar and composer in the desktop fixture. Verify that persistence plans a single snapshot for a cross-page move. Rendering and commit planning use existing test seams.
