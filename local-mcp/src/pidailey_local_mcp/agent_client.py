"""One-shot approved agent channel, never a fallback to read-only or Server."""
from __future__ import annotations
import time
from .client import BrokerClient
from .wire import VERSION, Unavailable, recv, send
from .agent_wire import validate_args, validate_grant, validate_task

class AgentBrokerClient(BrokerClient):
    def __init__(self,sock):
        super().__init__(sock)
        self._grant=None
        self._revision=None
        # Named peer needs explicit native user approval, then verified grant.
        self._sock.settimeout(65)

    def _exchange(self,op,args):
        self._seq+=1;seq=self._seq
        send(self._sock,{"v":VERSION,"seq":seq,"op":op,"args":args})
        data=recv(self._sock)
        if (type(data.get("seq")) is not int or data["seq"]!=seq or type(data.get("v")) is not int or data["v"]!=VERSION
            or data.keys()!={"v","seq","ok","data"} or data["ok"] is not True):raise Unavailable()
        return data["data"]

    def establish(self):
        """Obtain native-prepared grant once before offering any agent tools."""
        with self._lock:
            if self._closed or self._grant is not None:raise Unavailable()
            try:
                self._grant=validate_grant(self._exchange("describe_agent_grant",{}))
                self._revision=self._grant["revision"]
                self._sock.settimeout(75)
            except (OSError,EOFError,ValueError,TypeError,RecursionError,Unavailable):
                self.close();raise Unavailable() from None

    def call(self,op,args):
        validate_args(op,args)
        if op=="describe_agent_grant":raise Unavailable()
        with self._lock:
            if self._closed or self._grant is None:raise Unavailable()
            if int(time.time())>=self._grant["expires_at"]:
                self.close();raise Unavailable()
            try:
                result=validate_task(self._exchange(op,args),self._grant,op,self._revision)
                if op=="update_assigned_progress" and result["progress"]!=args["progress"]:raise Unavailable()
                self._revision=result["revision"]
                return result
            except (OSError,EOFError,ValueError,TypeError,RecursionError,Unavailable):
                # Denial or uncertain mutation cannot be blindly retried on this
                # grant. Reopen via native authoritative state and approval.
                self.close();raise Unavailable() from None
