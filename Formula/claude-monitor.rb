class ClaudeMonitor < Formula
  desc "Floating widget for Claude usage limits and running agents"
  homepage "https://github.com/abdelrhmanmostafa/claude-monitor"
  url "https://github.com/abdelrhmanmostafa/claude-monitor.git",
      tag:      "v0.1.0",
      revision: "cdc48c57ab2184fbee061528a8354b95bd4674ab"

  depends_on "rust" => :build
  depends_on :macos

  def install
    cd "src-tauri" do
      # What `tauri build` runs; Homebrew has no package for that tool, so the app folder is put together below.
      system "cargo", "build", "--release", "--locked", "--features", "tauri/custom-protocol"
    end

    app = prefix/"Claude Monitor.app"
    (app/"Contents/MacOS").install "src-tauri/target/release/claude-monitor"
    (app/"Contents/Resources").install "src-tauri/icons/icon.icns"
    (app/"Contents/Info.plist").write <<~XML
      <?xml version="1.0" encoding="UTF-8"?>
      <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
      <plist version="1.0">
      <dict>
        <key>CFBundleExecutable</key><string>claude-monitor</string>
        <key>CFBundleIconFile</key><string>icon.icns</string>
        <key>CFBundleIdentifier</key><string>dev.claudemonitor.widget</string>
        <key>CFBundleName</key><string>Claude Monitor</string>
        <key>CFBundlePackageType</key><string>APPL</string>
        <key>CFBundleShortVersionString</key><string>#{version}</string>
        <key>CFBundleVersion</key><string>#{version}</string>
        <key>LSUIElement</key><true/>
        <key>NSHighResolutionCapable</key><true/>
      </dict>
      </plist>
    XML
    system "codesign", "--force", "--sign", "-", app

    # Runs from a copy at a fixed path: Homebrew deletes old version folders, which would break "Start at login".
    (bin/"claude-monitor").write <<~SH
      #!/bin/bash
      set -euo pipefail
      new="#{opt_prefix}/Claude Monitor.app"
      app="$HOME/Applications/Claude Monitor.app"
      if ! diff -rq "$new" "$app" >/dev/null 2>&1; then
        pkill -x claude-monitor && sleep 1 || true
        mkdir -p "$HOME/Applications"
        rm -rf "$app"
        cp -R "$new" "$app"
      fi
      open "$app"
    SH
    chmod 0755, bin/"claude-monitor"
  end

  def caveats
    <<~TEXT
      Run this to open the widget, and again after each upgrade:
        claude-monitor

      To remove it completely, turn off "Start at login" in its menu, quit it, then:
        brew uninstall claude-monitor
        rm -rf ~/Applications/"Claude Monitor.app"
    TEXT
  end

  test do
    system "codesign", "--verify", prefix/"Claude Monitor.app"
  end
end
