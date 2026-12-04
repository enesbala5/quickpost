{ config, lib, pkgs, ... }:
let
  cfg = config.programs.quickpost;
  absolute = lib.types.strMatching "/.*";
  format = pkgs.formats.json {};
  managed = format.generate "quickpost-managed-modules.json" {
    version = 1;
    links = lib.mapAttrsToList (id: adapter: {
      inherit id;
      path = toString adapter.path;
    } // lib.optionalAttrs (adapter.envFile != null) {
      env_file = adapter.envFile;
    }) cfg.adapters;
  };
in {
  options.programs.quickpost = {
    enable = lib.mkEnableOption "Quickpost";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./package.nix {};
      defaultText = lib.literalExpression "the Quickpost package";
      description = "Package providing quickpost and quickpost-ui.";
    };
    adapters = lib.mkOption {
      default = {};
      description = "Trusted adapter directories, keyed by manifest id. Managed entries override CLI links.";
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          path = lib.mkOption {
            type = lib.types.either lib.types.path absolute;
            description = "Directory containing quickpost.json and the adapter executable.";
          };
          envFile = lib.mkOption {
            type = lib.types.nullOr absolute;
            default = null;
            description = "Absolute runtime path string to a private NAME=value file, not a Nix path or its contents.";
          };
        };
      });
    };
  };
  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];
    xdg.configFile."quickpost/managed-modules.json" = lib.mkIf (cfg.adapters != {}) { source = managed; };
  };
}
