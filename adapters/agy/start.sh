#!/usr/bin/env bash
jq -nc --rawfile r "$(dirname "$0")/rules.md" '{injectSteps:[{systemMessage:{systemMessage:$r}}]}'
