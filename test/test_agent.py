import importlib.util, json, os, socket, subprocess, sys, tempfile, threading, unittest
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.error import HTTPError
spec=importlib.util.spec_from_file_location('agent',os.path.join(os.path.dirname(__file__),'../agent/agent.py'));agent=importlib.util.module_from_spec(spec);spec.loader.exec_module(agent)
class RconTests(unittest.TestCase):
    def fixture(self,reply,auth=True):
        sock=socket.socket();sock.bind(('127.0.0.1',0));sock.listen();port=sock.getsockname()[1]
        def serve():
            with sock:
                c,_=sock.accept()
                with c:
                    c.sendall(b'Pass');c.sendall(b'word: ')
                    data=b''
                    while len(data)<32: data+=c.recv(32-len(data))
                    self.assertEqual(data,b'5f4dcc3b5aa765d61d8327deb882cf99')
                    c.sendall(b'Authenticated='+ (b'1' if auth else b'0')+b'\r\n')
                    if auth:
                        self.assertEqual(c.recv(100),b'ServerInfo\n')
                        for part in [reply[:4],reply[4:]]: c.sendall(part)
        t=threading.Thread(target=serve);t.start();return port,t
    def test_fragmented_documented_protocol(self):
        port,t=self.fixture(b'{\n"Successful":true,"ServerInfo":{"MapLabel":"UGC123","PlayerCount":"2/10"}}\r\n')
        value=agent.rcon(port,'password');t.join();self.assertEqual(value['players'],2);self.assertEqual(value['currentMap'],'UGC123');self.assertIsNone(value['build'])
    def test_auth_failure(self):
        port,t=self.fixture(b'',False)
        with self.assertRaisesRegex(ValueError,'authentication failed'): agent.rcon(port,'password')
        t.join()
    def test_unsuccessful_response(self):
        port,t=self.fixture(b'{"Successful":false}\r\n')
        with self.assertRaisesRegex(ValueError,'unsuccessful'): agent.rcon(port,'password')
        t.join()
    def test_startup_unknown_values_are_null(self):
        port,t=self.fixture(b'{"Successful":true,"ServerInfo":{"MapLabel":"","PlayerCount":"unknown"}}\r\n')
        value=agent.rcon(port,'password');t.join()
        self.assertIsNone(value['currentMap']);self.assertIsNone(value['players'])
class DirectoryTests(unittest.TestCase):
    def fixture(self, status, body):
        seen=[]
        class Handler(BaseHTTPRequestHandler):
            def do_POST(self):
                seen.append(self.path)
                self.rfile.read(int(self.headers.get('Content-Length',0)))
                self.send_response(status)
                if status==302: self.send_header('Location','/must-not-receive-credentials')
                self.end_headers(); self.wfile.write(body)
            def do_GET(self):
                seen.append(self.path);self.send_response(200);self.end_headers()
            def log_message(self,*args): pass
        server=HTTPServer(('127.0.0.1',0),Handler)
        thread=threading.Thread(target=server.serve_forever);thread.start()
        self.addCleanup(lambda: (server.shutdown(),server.server_close(),thread.join()))
        return 'http://127.0.0.1:'+str(server.server_port), seen
    def test_redirect_does_not_forward_credentials(self):
        base,seen=self.fixture(302,b'')
        with self.assertRaises(HTTPError) as caught: agent.request(base,'/redirect',{},'secret-fixture-token')
        self.assertEqual(caught.exception.code,302)
        self.assertEqual(seen,['/redirect'])
    def test_once_returns_failure_on_rejection_and_missing_acknowledgment(self):
        for status,body in [(500,b'{}'),(200,b'{}')]:
            with self.subTest(status=status):
                base,_=self.fixture(status,body)
                with tempfile.TemporaryDirectory() as folder:
                    path=os.path.join(folder,'agent.json')
                    with open(path,'w') as f: json.dump({'directory':base,'serverId':'fixture','token':'private-token'},f)
                    result=subprocess.run([sys.executable,agent.__file__,'--directory',base,'--config',path,'--once'],capture_output=True,text=True,timeout=10)
                    self.assertNotEqual(result.returncode,0)
                    self.assertNotIn('private-token',result.stdout+result.stderr)
    def test_rejects_url_credentials_queries_and_remote_http(self):
        for url in ['https://user:password@example.org','https://example.org?secret=code','http://example.org','https:///missing-host']:
            with self.subTest(url=url),self.assertRaises(ValueError): agent.directory_url(url)
        self.assertEqual(agent.directory_url('https://example.org/'),'https://example.org')
    def test_oversized_directory_response_is_rejected(self):
        base,_=self.fixture(200,b' '*65537)
        with self.assertRaisesRegex(ValueError,'too large'): agent.request(base,'/report',{})
if __name__=='__main__': unittest.main()
