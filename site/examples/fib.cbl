      *> Fibonacci numbers with PIC 9(18) arithmetic, printed
      *> through a comma-edited picture.
       IDENTIFICATION DIVISION.
       PROGRAM-ID. FIB.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01 A          PIC 9(18) VALUE 0.
       01 B          PIC 9(18) VALUE 1.
       01 T          PIC 9(18).
       01 N          PIC 99 VALUE 0.
       01 BIG-OUT    PIC ZZZ,ZZZ,ZZZ,ZZZ,ZZZ,ZZ9.
       PROCEDURE DIVISION.
           PERFORM UNTIL N > 78
               MOVE A TO BIG-OUT
               IF N < 12 OR N > 72
                   DISPLAY "F(" N ") = " BIG-OUT
               ELSE
                   IF N = 12
                       DISPLAY "   ..."
                   END-IF
               END-IF
               IF N < 78
                   COMPUTE T = A + B
                   MOVE B TO A
                   MOVE T TO B
               END-IF
               ADD 1 TO N
           END-PERFORM
           STOP RUN.
