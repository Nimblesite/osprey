# osprey: flavor=python
"""`issue_graph`: draw a GitHub repository's open-issue graph [ISSUE-GRAPH-CLI]."""

from issue_graph import Cli


def main():
    return Cli.status(args(), unwrap_or(env("GITHUB_REPOSITORY"), ""))
