# Nix / Home Manager

Import the flake's `homeManagerModules.default`. It defaults
`programs.quickpost.package` to this flake's package for the host system.
Enable with `programs.quickpost.enable = true;`.

`programs.quickpost.adapters` is an attribute set keyed by the adapter's
manifest `id`. Each entry requires `path`, the directory containing
`quickpost.json`, and may set optional `envFile` to an absolute private
`NAME=value` file. Home Manager continuously writes the declarative overlay to
`$XDG_CONFIG_HOME/quickpost/managed-modules.json`; IDs in it override mutable
links and cannot be linked or unlinked until removed from Nix. Mutable links
and the bundled Zernio link remain user-managed.

The separate overlay leaves `modules.json` untouched. Removing an adapter
from the Nix configuration reveals any prior mutable link with that ID.

Example host configuration for Karakeep:

```nix
{ config, ... }:
{
  programs.quickpost = {
    enable = true;
    adapters.karakeep = {
      path = /home/alice/dev/quickpost/adapters/karakeep;
    };
  };
}
```

Configure the adapter at runtime using `KARAKEEP_SERVER_ADDR` and
`KARAKEEP_API_KEY`, or its private `karakeep.env` file as described in the
[adapter documentation](../adapters/karakeep/README.md). Never put credentials
directly in Nix expressions.
