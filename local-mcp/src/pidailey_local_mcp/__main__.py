"""Only the approved desktop can supply its authenticated channel."""
import sys
from .client import BrokerClient
from .wire import ERROR, Unavailable

def main():
    try:
        if len(sys.argv) == 1:
            broker = BrokerClient.from_inherited()
        elif len(sys.argv) == 3 and sys.argv[1] == "--socket":
            broker = BrokerClient.from_approved_path(sys.argv[2])
        else:
            raise Unavailable()
    except Unavailable:
        print(ERROR, file=sys.stderr)
        return 2
    try:
        from .server import build_mcp
        build_mcp(broker).run(transport="stdio")
    finally:
        broker.close()
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
