class Notchbar < Formula
  desc "Paint a menu-bar-tall black band on your wallpaper so the notch disappears"
  homepage "https://github.com/rinsane/notchbar"
  url "https://github.com/rinsane/notchbar/archive/refs/tags/v0.1.0.tar.gz"
  sha256 "REPLACE_AFTER_TAG"
  license "MIT"

  depends_on "rust" => :build
  depends_on :macos

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "notchbar", shell_output("#{bin}/notchbar --help")
  end
end
