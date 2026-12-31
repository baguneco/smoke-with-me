{
  description = "Smoke with Me wallpaper host for Hyprland";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      eachSystem = nixpkgs.lib.genAttrs systems;

      packageFor = system:
        let
          pkgs = import nixpkgs { inherit system; };
        in
        pkgs.stdenv.mkDerivation {
          pname = "smoke-with-me-linux";
          version = "0.1.0";
          src = self;
          strictDeps = true;

          nativeBuildInputs = with pkgs; [
            cmake
            pkg-config
            python3
            qt6.wrapQtAppsHook
          ];

          buildInputs = with pkgs; [
            hyprtoolkit
            qt6.qtbase
            qt6.qtwebengine
            qt6.qtwayland
            qt6.qtimageformats
            cairo
            libdrm
          ];

          configurePhase = ''
            runHook preConfigure
            cmake -S linux -B build \
              -DCMAKE_BUILD_TYPE=Release \
              -DCMAKE_INSTALL_PREFIX="$out"
            runHook postConfigure
          '';

          buildPhase = ''
            runHook preBuild
            cmake --build build --parallel "$NIX_BUILD_CORES"
            runHook postBuild
          '';

          doCheck = true;
          checkPhase = ''
            runHook preCheck
            python3 build.py --check
            runHook postCheck
          '';

          installPhase = ''
            runHook preInstall
            install -Dm755 build/smoke-with-me-linux \
              "$out/bin/smoke-with-me-linux"
            install -Dm644 dist/index.html \
              "$out/share/smoke-with-me/dist/index.html"
            cat > "$out/bin/smoke-with-me" <<EOF
            #!/bin/sh
            export QSG_RHI_BACKEND=vulkan
            export QTWEBENGINE_CHROMIUM_FLAGS="--use-gl=angle --enable-features=Vulkan --use-vulkan=native"
            exec "$out/bin/smoke-with-me-linux" \
              "$out/share/smoke-with-me/dist/index.html" "\$@"
            EOF
            chmod 755 "$out/bin/smoke-with-me"
            runHook postInstall
          '';

          meta = {
            description = "Hyprland wallpaper host for Smoke with Me";
            mainProgram = "smoke-with-me";
            platforms = systems;
          };
        };
    in
    {
      packages = eachSystem (system:
        let package = packageFor system;
        in {
          default = package;
          smoke-with-me-linux = package;
        });

      apps = eachSystem (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/smoke-with-me";
        };
      });

      devShells = eachSystem (system:
        let
          pkgs = import nixpkgs { inherit system; };
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cmake
              pkg-config
              python3
              hyprtoolkit
              qt6.qtbase
              qt6.qtwebengine
              qt6.qtwayland
              qt6.qtimageformats
              cairo
              libdrm
            ];
          };

          native = pkgs.mkShell {
            packages = with pkgs; [ cargo rustc gcc wayland libxkbcommon vulkan-loader ];
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
              wayland libxkbcommon vulkan-loader
            ]);
          };
        });

      nixosModules.default = { config, lib, pkgs, ... }:
        let
          cfg = config.programs.smoke-with-me;
        in
        {
          options.programs.smoke-with-me = {
            enable = lib.mkEnableOption "the Smoke with Me Hyprland wallpaper";
            package = lib.mkOption {
              type = lib.types.package;
              default = self.packages.${pkgs.system}.default;
              defaultText = lib.literalExpression
                "inputs.smoke-with-me.packages.\${pkgs.system}.default";
              description = "Package providing the Smoke with Me wallpaper host.";
            };
          };

          config = lib.mkIf cfg.enable {
            environment.systemPackages = [ cfg.package ];

            systemd.user.services.smoke-with-me = {
              description = "Smoke with Me Hyprland wallpaper";
              wantedBy = [ "graphical-session.target" ];
              partOf = [ "graphical-session.target" ];
              after = [ "graphical-session.target" ];
              serviceConfig = {
                ExecStart = "${cfg.package}/bin/smoke-with-me";
                Restart = "on-failure";
              };
            };
          };
        };
    };
}
