# Line ends of copied text

What you copy in yoke has Linux line ends in other programs, whatever the file has. **Copy with Linux or Windows Line Ends**, in the palette, changes to the other kind, and so does this in `settings.toml`:

```toml
copy-line-ends = "windows"  # or "linux"
```

Files keep their own line ends, and pasted text gets those of the file that it goes to.

With Windows line ends, tmux's own paste command can double them in other programs. In yoke they are right, unless tmux runs on your own computer and yoke on another over SSH.
