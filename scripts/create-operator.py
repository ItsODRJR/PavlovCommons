from contextlib import closing
"""Create one operator offline, with interactive hidden password input.
Stop the directory first. Run as its service user, never pass passwords in arguments.
"""
import argparse, getpass, hashlib, re, secrets, sqlite3, uuid

def create(database,email,password):
    email=email.strip().lower()
    if not re.fullmatch(r"[^\s@]+@[^\s@]+\.[^\s@]+",email) or len(email)>254:
        raise ValueError("Valid email required")
    if not 12<=len(password)<=256: raise ValueError("Password must contain 12–256 characters")
    salt=secrets.token_hex(32)
    digest=hashlib.scrypt(password.encode(),salt=salt.encode(),n=16384,r=8,p=1,dklen=64).hex()
    # mode=rw refuses an accidental new database if the path is wrong.
    from pathlib import Path
    with closing(sqlite3.connect(Path(database).resolve().as_uri()+"?mode=rw",uri=True)) as db, db:
        db.execute("INSERT INTO users(id,email,password,salt) VALUES(?,?,?,?)",(str(uuid.uuid4()),email,digest,salt))

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--database',required=True);p.add_argument('--email',required=True);a=p.parse_args()
    password=getpass.getpass('New operator password: ')
    if password!=getpass.getpass('Repeat password: '):raise ValueError('Passwords differ')
    create(a.database,a.email,password)
    print('Operator created. Restart the directory and sign in over HTTPS.')
if __name__=='__main__':main()
