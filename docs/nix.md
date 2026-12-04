# Installing Quickpost with Nix

`nix run github:enesbala5/quickpost -- --help` runs the CLI. The package also includes the `quickpost-ui` composer, Node.js and bundled adapters. With flakes enabled, use `nix profile install github:enesbala5/quickpost` to put both binaries on PATH. In Hyprland bind `quickpost toggle`; no checkout or dev shell is needed.

For a NixOS system flake, add this input:

```nix
inputs.quickpost.url = "github:enesbala5/quickpost";
inputs.quickpost.inputs.nixpkgs.follows = "nixpkgs";
```

Add `inputs.quickpost.packages.${pkgs.stdenv.hostPlatform.system}.default` to `environment.systemPackages` for a package-only installation. Alternatively import the Home Manager module **in the user's Home Manager configuration**:

```nix
{ config, inputs, osConfig, ... }: {
  imports = [ inputs.quickpost.homeManagerModules.default ];
  programs.quickpost = {
    enable = true;
    adapters.karakeep = {
      path = "${config.programs.quickpost.package}/share/quickpost/adapters/karakeep";
      envFile = osConfig.age.secrets.quickpost-secrets.path;
      # Without agenix, use an absolute runtime string instead:
      # envFile = "${config.home.homeDirectory}/.config/quickpost/karakeep.env";
    };
  };
}
```

For the agenix example, import agenix in NixOS and declare `age.secrets.quickpost-secrets = { file = ./quickpost-secrets.age; owner = "alice"; mode = "0400"; };` with your own username. Encrypt to the host identity and your editing key. Other secret managers work too: pass the decrypted **path string**, never a Nix path literal to plaintext, `builtins.readFile`, or the credential itself. With standalone Home Manager use the runtime path from your own secret manager rather than `osConfig`.

**Adapter configuration.** Each key in `programs.quickpost.adapters` must match the adapter manifest ID. Supply a trusted adapter directory from a package, flake input, or canonical absolute path. Home Manager manages `quickpost/managed-modules.json` under the XDG config directory. Its entries take precedence over CLI links without overwriting `modules.json`; removing an entry reveals the previous link. With no declarations, linking works as before.

**Secrets.** `envFile` is optional, private to that adapter invocation, and read fresh before launch. Use a private regular file (`chmod 600`) with one literal, unquoted `NAME=value` per line; blank lines and `#` comment lines are ignored. No shell expansion. Karakeep expects `KARAKEEP_SERVER_ADDR` and `KARAKEEP_API_KEY`. Omitting `envFile` keeps the adapter's ordinary environment/private-file behavior. Only link trusted adapters; they run as your user.

**Build platforms.** The default outputs cover x86_64-linux and aarch64-linux. To supply your own Linux system list, override `quickpost.inputs.systems` with a flake like `nix-systems/default-linux` whose `default.nix` returns a list of system strings.
