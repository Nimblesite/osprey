# Set up this repo in Claude's cloud

Do this once. Afterwards `osprey` is in the environment list on your phone, the web and the desktop app.

1. Open https://claude.ai/code in a browser.
2. Click the first control under the message box, then **New environment**.
3. **Name:** `osprey`
4. **Setup script:** paste this:

```bash
#!/bin/bash
# Runs .devcontainer/setup.sh from the cloned repo.
{ find / -maxdepth 6 \( -path /proc -o -path /sys \) -prune -o -path '*/.devcontainer/setup.sh' -print0 2>/dev/null || true; } | xargs -0 -r -n1 bash
```

5. **Network access:** choose **Full**.
6. Click **Add environment**.

**Rather not fill in the form?** Click **Set up with Claude** in step 2's dialog, send it the name, script and network settings from this page, then check the card it shows and accept it.

**Start working:** pick the `osprey` repo and the `osprey` environment, or open
https://claude.ai/code?repositories=Nimblesite/osprey&environment=osprey

## Google Antigravity Cloud (Remote Agents)

No manual setup script is needed. [`.agents/environment.json`](.agents/environment.json) runs `bash .devcontainer/setup.sh` automatically on every new Remote Agents session from [antigravity.google.com](https://antigravity.google.com), the Antigravity App (**Remote**), Antigravity Mobile (Android/iOS), or `agy --remote-agent`. Connect `Nimblesite/osprey` under **Remote > GitHub Repositories** (requires a personal Google Account) and start working.
