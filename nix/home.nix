{ config, lib, pkgs, ... }:
let
  cfg = config.programs.quickpost;
  json = pkgs.formats.json {};
  declarativeLinks = lib.mapAttrsToList (id: adapter: {
    inherit id;
    path = toString adapter.path;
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
      default = null;
      defaultText = lib.literalExpression "null (provided by flake)";
      description = "Quickpost package.";
    };
    adapters = lib.mkOption {
      default = {};
      description = "Declaratively installed trusted Quickpost adapters, keyed by manifest id.";
      type = lib.types.attrsOf (lib.types.submodule ({ ... }: {
        options = {
          path = lib.mkOption { type = lib.types.path; description = "Directory containing quickpost.json and adapter code."; };
        };
      }));
    };
  };
  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];
    xdg.configFile."quickpost/managed-modules.json".source = managed;
    assertions = [ { assertion = cfg.package != null; message = "programs.quickpost.package must be supplied by the flake."; } ];
  };
}
