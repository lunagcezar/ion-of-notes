# Spec 312 — Image actions and viewer

Show image actions on hover and focus. Support block comments, captions,
nondestructive crop, PNG download, and a shared block action menu. The
expanded viewer fits the image below the window controls and supports zoom
and panning when the image exceeds the viewing area.

Given an image, when the user confirms a crop, then the block shows the
selected region and keeps the original PNG available for download. Given an
expanded image, when the user zooms and drags it, then the viewport clips the
image and window controls stay outside the overlay. Escape closes it.

Check crop normalization, serialized storage and the desktop image controls.
