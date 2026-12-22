# R1999 launcher

The launcher starts the three local servers, records battle logs, starts the existing Patch launcher and monitors game shutdown. It retains an existing sonetto.dll and does not overwrite it.

Copy r1999-launcher.ini.example to r1999-launcher.ini and set game_dir to the directory containing reverse1999.exe. server_root contains Server and Patch. Existing Patch files and matching game resource tables must be provided separately.

For skin backgrounds and ultimate animation skipping, start ultimate-skip.exe, whose INI points to this launcher. The matching ultimate-skip-hook.dll must stay beside ultimate-skip.exe.

Build using cargo build --release --manifest-path launcher/Cargo.toml on Windows. For the elevation manifest set R1999_EMBED_ELEVATION=1 and R1999_RC to the Windows SDK resource compiler. A MinGW build uses R1999_WINDRES instead. Runtime logs can contain account data and must be redacted before sharing.
