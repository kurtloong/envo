# /// script
# requires-python = ">=3.10"
# dependencies = ["mcp>=1.12,<2"]
# ///
"""stdio adapter for one configured pair of Envo files."""
import argparse
import subprocess
from pathlib import Path

from mcp.server.fastmcp import FastMCP

parser = argparse.ArgumentParser()
parser.add_argument("--file", type=Path, required=True)
parser.add_argument("--example", type=Path, required=True)
parser.add_argument("--cli", default="envo-env")
config = parser.parse_args()
server = FastMCP("Envo")


def run(*args: str | Path) -> str:
    result = subprocess.run([config.cli, *args], capture_output=True, encoding="utf-8", check=False)
    if result.returncode:
        raise ValueError(result.stderr.strip() or "Envo command failed")
    return result.stdout


@server.tool()
def list_env_keys() -> list[str]:
    """List variable names in the configured local dotenv file."""
    return run("keys", config.file).splitlines()


@server.tool()
def missing_env_keys() -> list[str]:
    """List example keys absent from the local file. An empty value counts as present."""
    return run("missing", config.example, config.file).splitlines()


@server.tool()
def create_env_example() -> str:
    """Create the configured example file with empty assignments. An existing file is preserved."""
    run("template", config.file, config.example)
    return "Example created"


if __name__ == "__main__":
    server.run(transport="stdio")
