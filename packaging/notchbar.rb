class Notchbar < Formula
  desc "Paint a menu-bar-tall black band on your wallpaper so the notch disappears"
  homepage "https://github.com/rinsane/notchbar"
  url "https://github.com/rinsane/notchbar/archive/refs/tags/v0.2.0.tar.gz"
  sha256 "445942087360c783325ca3f7620be551ba37ac3cc3b26d8a12e084c6d84d270a"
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
