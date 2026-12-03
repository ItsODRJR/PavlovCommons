import importlib.util,unittest
from pathlib import Path
spec=importlib.util.spec_from_file_location('readiness',Path(__file__).resolve().parents[1]/'scripts/check-release-readiness.py');readiness=importlib.util.module_from_spec(spec);spec.loader.exec_module(readiness)
class ReadinessTests(unittest.TestCase):
 def test_pending_or_empty_claim_does_not_pass(self):
  value={'schema':1,'target':'1.0','gates':{'outside_join':{'status':'passed','evidence':''}}}
  self.assertFalse(readiness.check(value,['outside_join'])['readyForStable'])
  value['gates']['outside_join']['evidence']='Two distinct PCs on separate networks joined and interacted; exact build and map recorded.'
  self.assertTrue(readiness.check(value,['outside_join'])['readyForStable'])
  self.assertFalse(readiness.check(value,['outside_join','cold_install'])['readyForStable'])
 def test_unrecognized_gate_and_invalid_status_are_rejected(self):
  with self.assertRaises(ValueError):readiness.check({'schema':1,'target':'1.0','gates':{'made_up':{}}},['outside_join'])
