# FitLixo Studio — build orchestration.
#
# Thin driver: every target delegates to one pwsh script in scripts\make\,
# so there is no chained shell logic here. `make env` bootstraps pwsh 7
# (bundled dependency) through Windows PowerShell 5.1, which is always present.
#
# Environments: ENV=dev | staging | prod (default dev).
#   dev     — local certs (.local), coprocessor/diagnostics enabled
#   staging — local certs, prod-shaped artifact, staging channel
#   prod    — CI certs, release lane (CI only; local prod builds refuse)
#
# Common:
#   make env                 verify/install pwsh 7 + toolchain report
#   make doctor              CUDA 12/13 + MSVC toolset + GPU matrix
#   make extract             blob -> blob-base (git-committed; enables --3way)
#   make patch-gen           regenerate 0013 patches with clean prefixes
#   make build               launcher (release)
#   make test                workspace tests
#   make smoke               fatbin AOT/JIT verification + CUDA parity tests
#   make release ENV=dev     full local release into dist\<ENV>\
#   make clean               remove build-work + dist (keeps target\)

ENV ?= dev

PS := powershell -NoProfile -ExecutionPolicy Bypass -File
P := pwsh -NoProfile -ExecutionPolicy Bypass -File

help:
	@echo FitLixo Studio targets:
	@echo   make env                install/verify pwsh 7 + toolchain
	@echo   make doctor             CUDA 12/13, MSVC toolsets, GPU matrix
	@echo   make runtime-init            init/verify the runtime subrepo (idempotent)
	@echo   make runtime-patch-apply     one-time bridge: legacy stack -^> fitlixo branch
	@echo   make patch-gen               export the canonical patch pair from the branch
	@echo   make build              launcher release build
	@echo   make test               workspace tests
	@echo   make smoke              fatbin AOT/JIT + CUDA parity smokes
	@echo   make release ENV=dev    full local release into dist\^<ENV^>
	@echo   make clean              remove build-work and dist

env:
	@$(PS) scripts\make\bootstrap.ps1

doctor:
	@$(P) scripts\make\doctor.ps1

extract:
	@$(P) scripts\make\extract.ps1

runtime-init:
	@$(P) scripts\make\runtime-init.ps1

runtime-patch-apply:
	@$(P) scripts\make\runtime-patch-apply.ps1

patch-gen:
	@$(P) scripts\make\patch-gen.ps1

build:
	@$(P) scripts\make\build.ps1 -Mode build

test:
	@$(P) scripts\make\build.ps1 -Mode test

smoke:
	@$(P) scripts\make\build.ps1 -Mode smoke

release:
	@$(P) scripts\make\release.ps1 -Env $(ENV)

clean:
	@$(PS) scripts\make\build.ps1 -Mode clean
