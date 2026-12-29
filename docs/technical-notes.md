# Technical notes: focus and pasting on Windows

Emulator (Wine 9, Notepad): opened 50 times, closed 50 times, 41 pastes out of 41 arrived in the text.
Later confirmed on a real PC with a text editor, Word, a browser and File Explorer.

Techniques used in the program:

1. Register the shortcut on a message window, not on the thread.
2. Give the focus back to the app **before** hiding the menu, also with Esc and with the shortcut.
3. After switching windows, wait until the inner control has the focus (`GetGUIThreadInfo`), then 40 ms more.
4. Before Ctrl+V, always send the release of Shift and Alt, with Ctrl already down: the app did not see the real one.
5. winit ignores the pointer if it reappears at the same position in the window: read it again with `GetCursorPos` when opening, or the first click can be lost.
6. "Keys sent" does not mean "pasted": tests must check the text that arrived.
7. With Shift held down, pasting waited up to 0.5 s. The wait can be removed: the releases and Ctrl+V go out in a single block that cannot be interrupted.
