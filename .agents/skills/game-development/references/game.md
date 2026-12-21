# Game design and verification outline

- **Loop.** Define what the player perceives, chooses, risks and learns. Describe start, win or loss, pause and replay.
- **Feel.** Specify camera, units, input response, animation, sound and accessible alternatives.
- **Rules.** Give one concrete starting fixture, ordered actions and expected state after each decision. Include a boundary case and a restart.
- **Content.** List only the assets needed for the slice with source, permission, owner and loading lifetime.
- **Evidence.** Record build, device, seed, save version, frame captures and measured limits. Distinguish a simulated replay from a human playtest.

Example: in a turn-based garden puzzle, spending the last water token must resolve growth before evaluating the win condition. Replay the same moves at different display rates, then reload just before the last move and verify the same result.
