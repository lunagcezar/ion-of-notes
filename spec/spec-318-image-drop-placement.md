# Spec 318 — Image drop placement

Image 1 shows an insertion line between blocks during a native file drag.

- Given a supported image over an editable document, when it is dragged across blocks, then show the insertion boundary under the pointer.
- Given a drop at that boundary, when the image is decoded, then insert it there. Keep the boundary if the backend loses the pointer on the drop frame.
- Given no position from the platform or a recent editor drag, when the file is dropped, then leave the document unchanged and show feedback.

Exercise drops with and without same-frame coordinates through the desktop frame. Verify the saved neighbors. The frame test feeds native input events directly. Manual Windows Explorer drag is a separate verification of OS event delivery.
