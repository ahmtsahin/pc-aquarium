# Data files

`ipcountry.bin` maps IP address ranges to country codes. It is built into the program so that
the country of a connection can be looked up without sending the address anywhere.

It is derived from the free **IP to Country Lite** database by [DB-IP](https://db-ip.com)
(December 2026 edition), licensed under
[Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/).
The conversion is done by `src/bin/geoprep.rs`; see "Build from source" in the main README.
