# Linux/NixOS development shell for crates.io gpui 0.2.2 + gpui-component
# and the Quickpost CLI. Enter: nix-shell --max-jobs 1 --cores 1
# Check prerequisites without compiling: scripts/dev-env --check
{ pkgs ? import <nixpkgs> {} }:
let
  nativeLibraries = with pkgs; [
    alsa-lib
    fontconfig
    freetype
    expat
    libxkbcommon
    libxcb
    libx11
    libxcursor
    libxi
    libxrandr
    libxrender
    libxfixes
    wayland
    vulkan-loader
    libGL
    openssl
    zlib
    zstd
  ];
in
pkgs.mkShell {
  strictDeps = true;
  nativeBuildInputs = with pkgs; [
    cargo rustc rustfmt gcc pkg-config cmake ninja perl python3 nodejs
    clang llvmPackages.libclang fontconfig
  ];
  buildInputs = nativeLibraries;

  LIBCLANG_PATH = "${pkgs.lib.getLib pkgs.llvmPackages.libclang}/lib";
  # GPUI loads graphics/window-system libraries dynamically on Linux.
  # Runtime still needs the host GPU driver and DISPLAY or WAYLAND_DISPLAY;
  # keep XDG_RUNTIME_DIR and the compositor environment from the login session.
  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath nativeLibraries;
  FONTCONFIG_FILE = "${pkgs.fontconfig.out}/etc/fonts/fonts.conf";
  FONTCONFIG_PATH = "${pkgs.fontconfig.out}/etc/fonts";

  # A conservative default for this memory-constrained host; explicit user
  # overrides are respected. Do not run concurrent cargo builds.
  shellHook = ''
    export CARGO_BUILD_JOBS="''${CARGO_BUILD_JOBS:-1}"
    export CARGO_PROFILE_DEV_DEBUG="''${CARGO_PROFILE_DEV_DEBUG:-0}"
    export CARGO_PROFILE_TEST_DEBUG="''${CARGO_PROFILE_TEST_DEBUG:-0}"
  '';
}
