#!/bin/sh
# Regenerates the menu-bar template icon from the Nodevan mark.
set -eu
cd "$(dirname "$0")/.."
swift scripts/make-tray-icons.swift
