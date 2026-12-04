{ lib
, rustPlatform
, pkg-config
, cmake
, ninja
, perl
, python3
, clang
, llvmPackages
, makeWrapper
, nodejs
, alsa-lib
, fontconfig
, freetype
, expat
, libxkbcommon
, libxcb
, libx11
, libxcursor
, libxi
, libxrandr
, libxrender
, libxfixes
, wayland
, vulkan-loader
, libGL
, openssl
, zlib
, zstd
}:
let
  runtimeLibraries = [
    alsa-lib fontconfig freetype expat libxkbcommon libxcb libx11
    libxcursor libxi libxrandr libxrender libxfixes wayland
    vulkan-loader libGL openssl zlib zstd
  ];
in
rustPlatform.buildRustPackage {
  pname = "quickpost";
  version = "0.1.0";
  # Keep local build artifacts and private environment files out of the Nix source.
  src = lib.cleanSourceWith {
    src = ../.;
    filter = path: type:
      let name = baseNameOf path;
      in !(name == ".git" || name == "target" || name == "result"
        || name == "node_modules" || lib.hasPrefix ".env" name);
  };
  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [ pkg-config cmake ninja perl python3 clang makeWrapper nodejs ];
  # Ninja is needed by CMake dependencies, not as the workspace build phase.
  dontUseNinjaBuild = true;
  dontUseNinjaCheck = true;
  dontUseNinjaInstall = true;
  buildInputs = runtimeLibraries;
  LIBCLANG_PATH = "${lib.getLib llvmPackages.libclang}/lib";

  # The workspace default excludes the GPUI desktop crate.
  cargoBuildFlags = [ "--workspace" ];
  cargoTestFlags = [ "--workspace" ];

  postInstall = ''
    mkdir -p "$out/share/quickpost"
    cp -r adapters sdk templates "$out/share/quickpost/"
    wrapProgram "$out/bin/quickpost" \
      --prefix PATH : "$out/bin:${lib.makeBinPath [ nodejs ]}" \
      --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath runtimeLibraries}"
    wrapProgram "$out/bin/quickpost-ui" \
      --prefix PATH : "$out/bin:${lib.makeBinPath [ nodejs ]}" \
      --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath runtimeLibraries}" \
      --set FONTCONFIG_FILE "${fontconfig.out}/etc/fonts/fonts.conf"
  '';

  meta = {
    description = "Hyprland-first composer and CLI with JavaScript adapters";
    platforms = lib.platforms.linux;
    mainProgram = "quickpost";
  };
}
