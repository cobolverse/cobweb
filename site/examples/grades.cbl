      *> EVALUATE with THRU ranges, level-88 condition names and
      *> a SORTed table.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. GRADES.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 SCORES        PIC 999 OCCURS 8 TIMES.
       01 I             PIC 9.
       01 SCORE         PIC 999.
       01 LETTER        PIC X.
       01 HONORS-FLAG   PIC X VALUE "N".
          88 ON-HONORS  VALUE "Y".
       01 SUM-SCORES    PIC 9(4) VALUE 0.
       01 AVERAGE       PIC 999V9.
       01 AVG-OUT       PIC ZZ9.9.
       PROCEDURE DIVISION.
           MOVE 91 TO SCORES(1)  MOVE 78 TO SCORES(2)
           MOVE 85 TO SCORES(3)  MOVE 62 TO SCORES(4)
           MOVE 99 TO SCORES(5)  MOVE 70 TO SCORES(6)
           MOVE 54 TO SCORES(7)  MOVE 88 TO SCORES(8)
           SORT SCORES DESCENDING
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 8
               MOVE SCORES(I) TO SCORE
               ADD SCORE TO SUM-SCORES
               EVALUATE SCORE
                   WHEN 90 THRU 100  MOVE "A" TO LETTER
                   WHEN 80 THRU 89   MOVE "B" TO LETTER
                   WHEN 70 THRU 79   MOVE "C" TO LETTER
                   WHEN 60 THRU 69   MOVE "D" TO LETTER
                   WHEN OTHER        MOVE "F" TO LETTER
               END-EVALUATE
               IF SCORE >= 90
                   SET ON-HONORS TO TRUE
               ELSE
                   MOVE "N" TO HONORS-FLAG
               END-IF
               IF ON-HONORS
                   DISPLAY "STUDENT " I "  " SCORE "  " LETTER "  HONORS"
               ELSE
                   DISPLAY "STUDENT " I "  " SCORE "  " LETTER
               END-IF
           END-PERFORM
           COMPUTE AVERAGE ROUNDED = SUM-SCORES / 8
           MOVE AVERAGE TO AVG-OUT
           DISPLAY "CLASS AVERAGE " AVG-OUT
           STOP RUN.
