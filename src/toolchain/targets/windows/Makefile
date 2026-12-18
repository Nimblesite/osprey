# The desktop apps on Windows, each its own MSIX package in an AppContainer on the WinUI host
# [WINUI-HOST-SANDBOX], as apps.json beside this file describes them. Run from PowerShell with GNU make
# on the PATH; src/toolchain/hosts/winui/app.ps1 builds and registers each. macOS: macos.
# Each app's tests: src/toolchain/targets/windows/tests, and with no host at all, src/toolchain/targets/tests.
ROOT ?= ../../../..
APP_PS1 ?= pwsh -NoProfile -File $(ROOT)/src/toolchain/hosts/winui/app.ps1

.PHONY: graphics signal-flow probe

## graphics: Build the Direct3D 12 graphics host and run the animated GPU demo from the MSYS2 UCRT64
##           shell. The Osprey sources are the same files macOS draws through Metal; SCENE=kali|opal|character
##           picks the scene. See https://github.com/Nimblesite/osprey-examples/blob/main/src/osprey/examples/graphics/README.md.
graphics:
	$(MAKE) -C $(ROOT) _graphics

## signal-flow: Open the signal-flow editor, a UI machine with four canvas skins, in its sandbox.
signal-flow:
	$(APP_PS1) -App signal-flow

## probe: Open the hosts' probe application (counter, note, load) in its sandbox.
probe:
	$(APP_PS1) -App probe
