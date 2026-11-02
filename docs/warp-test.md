# WARP experimental build

Branch: codex/warp-test-profile. This is an unsigned test installer.

Select a strategy ending in + WARP (TEST), start it, then connect the separately installed WARP client. Compare with the same strategy without WARP TEST. Stop before changing the selection. The GUI does not manage WARP itself.

The helper resolves the original official BAT and adds UDP 500,1701,4500,8095,2408 plus a fixed fake-packet profile using ACTIVE_GAME_UDP.bin. A temporary derivative BAT is created with create_new in the verified protected engine directory, preserving relative paths. Official files are not edited. The process receipt and recovery journal retain the full variant ID. Updates and rollback resolve the underlying official strategy.

This profile is based on MAKAKAIglitch/zapret-discord-youtube-warp at fc4b6472c34c2c5c52889dfb9fda0f1e1ed2058d. It does not change DNS settings or guarantee a fix for CF_DNS_LOOKUP_FAILURE. Its UDP ports are not restricted to Cloudflare destination addresses.

Pending user acceptance: UAC, GUI start/stop, WARP connection, Valorant latency, scan restoration, engine update/rollback. No live strategy was started during development. HTTP probes do not establish WARP tunnel or game functionality.
