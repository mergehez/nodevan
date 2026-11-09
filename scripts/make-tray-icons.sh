#!/bin/sh
# Regenerates both menu-bar icons from the cleaned V artwork.
set -eu
cd "$(dirname "$0")/.."
swift scripts/make-tray-icons.swift
