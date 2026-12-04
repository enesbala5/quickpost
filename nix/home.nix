self:
{ config, lib, pkgs, ... }:
let
  cfg = config.programs.quickpost;
  declarativeLinks = lib.mapAttrsToList (id: adapter: {
    inherit id;
    path = toString adapter.path;
  } // lib.optionalAttrs (adapter.envFile != null) {
    env_file = toString adapter.envFile;
  }) cfg.adapters;
  managed = pkgs.writeText "quickpost-managed-modules.json" (builtins.toJSON {
    version = 1;
    links = declarativeLinks;
  });
in {
  options.programs.quickpost = {
    enable = lib.mkEnableOption "Quickpost";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "quickpost.packages.\${system}.default";
      description = "Quickpost package.";
    };
    adapters = lib.mkOption {
      default = {};
      description = "Declaratively installed trusted Quickpost adapters, keyed by manifest id.";
      type = lib.types.attrsOf (lib.types.submodule ({ ... }: {
        options = {
          path = lib.mkOption {
            type = lib.types.path;
            description = "Directory containing quickpost.json and adapter code.";
          };
          envFile = lib.mkOption {
            type = lib.types.nullOr lib.types.path;
            default = null;
            description = "Optional absolute path to a private NAME=value env file for this adapter.";
          };
        };
      }));
    };
  };
  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];
    xdg.configFile."quickpost/managed-modules.json".source = managed;
  };
}
