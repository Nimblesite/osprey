# $1 message file. Commits everything of mine, merges the branch, builds, pushes.
cd /home/user/osprey; git add -A src/toolchain/crates; git commit -qF $1; git pull -q --rebase origin fix/release-blockers 2>&1 | tail -3
(cd src/toolchain && nice timeout 250 cargo check -p osprey-syntax -p osprey-cli --all-targets 2>&1 | grep "^error\|Finished" | head -5)
git push origin HEAD:fix/release-blockers 2>&1 | tail -1; git log --oneline -1
