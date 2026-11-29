import importlib.util
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT))
from hosttools.workshop import item_id, classify


class WorkshopTests(unittest.TestCase):
    def test_urls_ids_and_precision(self):
        self.assertEqual(item_id('https://steamcommunity.com/sharedfiles/filedetails/?id=99999999999999999999'),'99999999999999999999')
        for bad in ['0','-1','1.5','https://evil.example/?id=123','https://steamcommunity.com.evil.example/sharedfiles/filedetails/?id=123','123\n456']:
            with self.subTest(value=bad),self.assertRaises(ValueError):item_id(bad)
    def test_availability_does_not_imply_installed_or_loaded(self):
        result=classify('123',{'result':1,'publishedfileid':'123','consumer_app_id':555160,'title':'Map','visibility':0,'children':[{'publishedfileid':'789'}]})
        self.assertEqual(result['availability'],'available');self.assertEqual(result['compatibility'],'unknown')
        self.assertEqual(result['installedOnHost'],'unknown');self.assertEqual(result['installedOnPlayer'],'unknown')
        self.assertEqual(result['loadedInMatch'],'not-tested');self.assertEqual(result['dependencies'],['789'])
    def test_specific_unavailable_and_wrong_game_results(self):
        for code,status in [(9,'missing'),(15,'private'),(2,'unknown')]:self.assertEqual(classify('123',{'result':code})['availability'],status)
        self.assertEqual(classify('123',{'result':1,'publishedfileid':'123','consumer_app_id':999})['availability'],'incompatible')


@unittest.skipUnless(sys.platform.startswith('linux'),'Host lifecycle is Linux-only')
class LinuxHostTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from hosttools import hostctl
        cls.host=hostctl
    def test_config_order_and_injection_rejection(self):
        text=self.host.config_text('Community',10,7777,'datacenter',['123','https://steamcommunity.com/sharedfiles/filedetails/?id=456','123'])
        self.assertLess(text.index('UGC123'),text.index('UGC456'));self.assertEqual(text.count('UGC123'),2)
        self.assertIn('bSecured=true',text)
        for name in ['hello\nServerKey=secret','unsafe"name']:
            with self.assertRaises(ValueError):self.host.config_text(name,10,7777,'datacenter',[])
        with self.assertRaises(ValueError):self.host.config_text('Test',25,7777,'datacenter',[])
        with self.assertRaises(ValueError):self.host.config_text('Test',10,65535,'datacenter',[])
    def test_no_live_pid_is_never_treated_as_running(self):
        with tempfile.TemporaryDirectory() as temp:
            folder=Path(temp);(folder/'game-process.json').write_text(json.dumps({'pid':99999999,'startTicks':None}))
            with patch.object(self.host,'process_identity',return_value=None):self.assertIsNone(self.host.active(folder))
            with patch.object(self.host,'process_identity',return_value='different'):self.assertIsNone(self.host.active(folder))
    def test_failed_second_config_write_restores_both_originals(self):
        with tempfile.TemporaryDirectory() as temp:
            folder=Path(temp)/'state';folder.mkdir();server=Path(temp)/'game';base=server/'Pavlov/Saved/Config'
            (base/'LinuxServer').mkdir(parents=True)
            (base/'LinuxServer/Game.ini').write_text('original game')
            (base/'RconSettings.txt').write_text('original admin')
            (folder/'Game.ini').write_text('new game');(folder/'RconSettings.txt').write_text('new admin')
            (folder/'validated.json').write_text('{}')
            state={'serverDir':str(server),'rotation':[],'rconPort':None}
            real_replace=os.replace
            def fail_admin(source,destination):
                if Path(destination).name=='RconSettings.txt':raise OSError('injected write failure')
                return real_replace(source,destination)
            with patch.object(self.host,'load_state',return_value=state),patch.object(self.host,'active',return_value=None),patch.object(os,'replace',side_effect=fail_admin):
                with self.assertRaises(OSError):self.host.apply_config(folder)
            self.assertEqual((base/'LinuxServer/Game.ini').read_text(),'original game')
            self.assertEqual((base/'RconSettings.txt').read_text(),'original admin')
            self.assertFalse(list(base.rglob('*.commons-staging')))
    def test_engine_config_normalization_keeps_restart_and_rotation_order(self):
        original=self.host.config_text('Community',10,7777,'datacenter',['123','456'])
        normalized=original.replace('ServerName="Community"','ServerName=Community').replace(', GameMode',',GameMode')
        self.assertTrue(self.host.config_matches(original,normalized))
        self.assertFalse(self.host.config_matches(original,normalized.replace('UGC123','UGC789')))
    def test_firewall_must_drop_non_loopback_rcon(self):
        records={'nftables':[{'table':{'comment':'PavlovCommons local RCON guard'}},{'chain':{'hook':'input','prio':-100}}, {'rule':{'expr':[
            {'match':{'op':'!=','left':{'meta':{'key':'iifname'}},'right':'lo'}},
            {'match':{'op':'==','left':{'payload':{'protocol':'tcp','field':'dport'}},'right':19100}}, {'drop':None}]}}]}
        fake=type('Result',(),{'returncode':0,'stdout':json.dumps(records)})()
        with patch.object(self.host.subprocess,'run',return_value=fake):self.assertTrue(self.host.firewall_verified(19100))
        records['nftables'][-1]['rule']['expr'][-1]={'accept':None};fake.stdout=json.dumps(records)
        with patch.object(self.host.subprocess,'run',return_value=fake):self.assertFalse(self.host.firewall_verified(19100))


if __name__=='__main__':unittest.main()
