# Claude Monitor

A small always-on-top window that shows your Claude 5-hour and weekly usage limits, and the agents Claude Code is running. It appears when you open Claude.

Unofficial: not made or endorsed by Anthropic. It reads usage from a service Anthropic doesn't document, so it may stop working at any time.

## Install on Windows

Download and run [claude-monitor-setup.exe](https://github.com/abdelrhmanmostafa/claude-monitor/releases/latest/download/claude-monitor-setup.exe). It needs no admin rights, and the widget updates itself.

The installer isn't code-signed, so Windows may warn about an unknown publisher, and Smart App Control blocks it.

You need Claude Code, signed in from a terminal or the VS Code extension.

## Install on a Mac

```
brew tap abdelrhmanmostafa/claude-monitor https://github.com/abdelrhmanmostafa/claude-monitor
brew install abdelrhmanmostafa/claude-monitor/claude-monitor
claude-monitor
```

You need Claude Code, signed in. To update:

```
brew upgrade claude-monitor
claude-monitor
```

## Privacy

The widget uses the login Claude Code saved on your computer and sends it only to Anthropic, to ask for your usage. On Windows it also checks this GitHub page for updates. Nothing else leaves your computer.

## Build it yourself

Mac: `bash build-mac.sh`. Windows: install Rust, the Visual Studio C++ build tools and Yarn, then `yarn install` and `yarn build --no-bundle`.
