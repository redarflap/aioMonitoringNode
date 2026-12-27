# An empty ESP-IDF project: only its bootloader gets built. See README.md.
cmake_minimum_required(VERSION 3.16)
set(COMPONENTS main)
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(bootloader_only)
