# Copying over SSH

yoke sends copied text to your terminal with the OSC 52 sequence. Ptyxis ignores it, so there use `Shift` and the mouse to select, then the terminal's own copy command. If your terminal does accept it and you use tmux, add this to `~/.tmux.conf`:

```
set -g set-clipboard on
```

To paste from your desktop, use the terminal's own paste command.
