      *> Sequential files: write a dataset, then read it back.
      *> After the run, the DATASETS tab shows TAPE.DAT; edit it
      *> there and run again to feed the program new records.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. DATASET.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT TAPE-FILE ASSIGN TO "TAPE.DAT".
       DATA DIVISION.
       FILE SECTION.
       FD TAPE-FILE VALUE OF FILE-ID "TAPE.DAT".
       01 TAPE-LINE       PIC X(23).
       WORKING-STORAGE SECTION.
       01 CITY-REC.
          05 REC-ID       PIC 9(3).
          05 FILLER       PIC X.
          05 REC-CITY     PIC X(12).
          05 REC-POP      PIC 9(7).
       01 WS-LINE         PIC X(23).
       01 EOF-FLAG        PIC X VALUE "N".
          88 AT-EOF       VALUE "Y".
       01 TOTAL-POP       PIC 9(8) VALUE 0.
       01 POP-OUT         PIC Z,ZZZ,ZZ9.
       01 TOTAL-OUT       PIC ZZ,ZZZ,ZZ9.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT TAPE-FILE
           MOVE SPACES TO CITY-REC
           MOVE 1 TO REC-ID  MOVE "SEATTLE"    TO REC-CITY
           MOVE 0755078 TO REC-POP  PERFORM PUT-REC
           MOVE 2 TO REC-ID  MOVE "PORTLAND"   TO REC-CITY
           MOVE 0630498 TO REC-POP  PERFORM PUT-REC
           MOVE 3 TO REC-ID  MOVE "BOISE"      TO REC-CITY
           MOVE 0237446 TO REC-POP  PERFORM PUT-REC
           MOVE 4 TO REC-ID  MOVE "SPOKANE"    TO REC-CITY
           MOVE 0230160 TO REC-POP  PERFORM PUT-REC
           CLOSE TAPE-FILE
           DISPLAY "WROTE TAPE.DAT; READING IT BACK"
           OPEN INPUT TAPE-FILE
           PERFORM UNTIL AT-EOF
               READ TAPE-FILE INTO WS-LINE
                   AT END
                       SET AT-EOF TO TRUE
                   NOT AT END
                       MOVE WS-LINE TO CITY-REC
                       ADD REC-POP TO TOTAL-POP
                       MOVE REC-POP TO POP-OUT
                       DISPLAY REC-ID " " REC-CITY POP-OUT
               END-READ
           END-PERFORM
           CLOSE TAPE-FILE
           MOVE TOTAL-POP TO TOTAL-OUT
           DISPLAY "TOTAL           " TOTAL-OUT
           STOP RUN.
       PUT-REC.
           MOVE CITY-REC TO TAPE-LINE
           WRITE TAPE-LINE.
