# Spec 311 — Image blocks

An image dropped in an editable page occupies its own block. It starts at
the content width, keeps its aspect ratio, and can be resized from either
edge while staying centered. Use the validated PNG loader already used for
cover images. Persist the normalized image and its presentation with the page
through the existing block contract.

Given an image block with a caption and stored width, when it round-trips
through the workspace and v2 block representations, then its data and layout
remain intact. Given a valid image dropped over the editor, when the native
frame processes it, then the block appears at the drop position. Dropping on
locked content or supplying malformed image data leaves the page unchanged.

Cover the serialized block and the native drop entry point. Reuse block
selection and edit transactions for persistence. Image-specific actions and
the expanded viewer follow in the next spec.
