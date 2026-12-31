class Echovena < Formula
  desc "Terminal music streamer, offline downloader, playlist sync & 60 FPS karaoke TUI"
  homepage "https://github.com/Ranoes/echovena"
  version "1.2.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/Ranoes/echovena/releases/download/v#{version}/echovena-macos-aarch64.tar.gz"
      sha256 "REPLACE_WITH_MACOS_AARCH64_SHA256"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/Ranoes/echovena/releases/download/v#{version}/echovena-linux-x86_64.tar.gz"
      sha256 "REPLACE_WITH_LINUX_X86_64_SHA256"
    end
  end

  def install
    bin.install "echovena"
    # Keep @executable_path/libportaudio.2.dylib next to the installed binary
    bin.install "libportaudio.2.dylib" if OS.mac? && File.exist?("libportaudio.2.dylib")
  end

  def caveats
    <<~EOS
      For YouTube streaming and audio decode fallback, install yt-dlp and ffmpeg:
        brew install yt-dlp ffmpeg
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/echovena --version")
  end
end
