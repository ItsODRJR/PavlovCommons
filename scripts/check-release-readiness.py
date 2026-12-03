#!/usr/bin/env python3
"""Fail stable release readiness until each required gate has explicit evidence."""
import argparse,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def check(evidence,required):
 if evidence.get('schema')!=1 or evidence.get('target')!='1.0' or not isinstance(evidence.get('gates'),dict):raise ValueError('Invalid release evidence schema')
 gates=evidence['gates'];unknown=set(gates)-set(required)
 if unknown:raise ValueError('Unknown release gates: '+', '.join(sorted(unknown)))
 missing=[]
 for name in required:
  value=gates.get(name,{})
  if value.get('status') not in ['pending','passed','failed','blocked',None]:raise ValueError('Invalid gate status: '+name)
  proof=value.get('evidence')
  if value.get('status')!='passed' or not isinstance(proof,str) or len(proof.strip())<20:missing.append(name)
 return {'readyForStable':not missing,'remaining':missing,'passed':len(required)-len(missing),'required':len(required)}
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--evidence',type=Path,default=ROOT/'docs/evidence/release-1.0-gates.json');p.add_argument('--report-only',action='store_true');a=p.parse_args()
 result=check(json.loads(a.evidence.read_text(encoding='utf-8')),json.loads((ROOT/'config/release-gates.json').read_text()))
 print(json.dumps(result,indent=2));raise SystemExit(0 if a.report_only or result['readyForStable'] else 1)
if __name__=='__main__':main()
